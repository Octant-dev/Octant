//! # Loads Tests
//!
//! Files opened from a dialog or a path: taken, refused, named, and never
//! opened twice.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/loads/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use octant_origin::ValueType;

#[test]
fn a_recording_arrives_with_every_numeric_view_built() {
    let folder = Folder::new("views-built");
    let path = folder.file(
        "t.csv",
        "time,f,i,b,m
0,1.5,1,true,RUN
1,2.5,2,false,IDLE
2,3.5,3,true,RUN
3,4.5,4,false,IDLE
4,5.5,5,true,RUN
5,6.5,6,false,IDLE
",
    );
    let mut files = files();
    let mut state = AppState::default();
    // `run` polls the load and never draws a frame, so what it finds is
    // what the worker built: a view built in a frame would still be
    // missing here, and would stall that frame instead.
    run(&mut files, &mut state, FileCommand::Open(vec![path]));
    let channels = &state.sources()[0].channels;
    let types: Vec<ValueType> = channels
        .iter()
        .map(octant_origin::Channel::value_type)
        .collect();
    assert_eq!(
        types,
        [
            ValueType::Float,
            ValueType::Integer,
            ValueType::Boolean,
            ValueType::State
        ],
        "the file holds one channel of each kind"
    );
    let built: Vec<bool> = state.sources()[0]
        .channels
        .iter()
        .map(octant_origin::Channel::numeric_built)
        .collect();
    assert_eq!(
        built, [true; 4],
        "float, integer, on/off and state channels are all drawn through `visible_points`"
    );
}

#[test]
fn a_csv_file_opens_as_a_source() {
    let folder = Folder::new("opens");
    let path = folder.file("Hop Test.csv", "time_ms,pressure [bar]\n0,1\n10,2\n");
    let mut state = AppState::default();
    run(&mut files(), &mut state, FileCommand::Open(vec![path]));
    let source = &state.sources()[0];
    assert_eq!(source.name, "hop_test");
    assert_eq!(source.file, "Hop Test.csv");
    assert_eq!(source.rows, 2);
    assert_eq!(source.channels[0].id().as_str(), "hop_test/pressure");
    assert!(state.notices().is_empty());
}

#[test]
fn the_sample_opens_once() {
    let mut state = AppState::default();
    let mut files = files();
    run(&mut files, &mut state, FileCommand::OpenSample);
    run(&mut files, &mut state, FileCommand::OpenSample);
    assert_eq!(state.sources().len(), 1);
    let source = &state.sources()[0];
    assert_eq!(source.name, "hop_test");
    assert_eq!(source.path(), Some(Path::new(SAMPLE_PATH)));
    assert_eq!(state.notices().len(), 1);
    assert_eq!(
        state.notices()[0].text,
        "hop_test.csv did not open: it is already open."
    );
}

#[test]
fn a_recording_over_the_most_recordings_is_refused_with_the_limit() {
    use crate::state::source::tests::source;
    let folder = Folder::new("too-many-recordings");
    let path = folder.file("one-more.csv", "time,a\n0,1\n1,2\n");
    let mut state = AppState::default();
    for n in 0..crate::workspace_file::MAX_SOURCES {
        let name = format!("s{n}");
        state.receive(LoadEvent::Finished {
            id: LoadId(n as u64),
            result: Ok(Box::new(source(&name, "time_s,x\n0,1\n1,2\n"))),
        });
    }
    assert_eq!(state.sources().len(), 256);
    run(&mut files(), &mut state, FileCommand::Open(vec![path]));
    assert_eq!(state.sources().len(), 256, "nothing was added");
    assert!(state.opening().is_empty(), "and no load started");
    assert_eq!(
        state.notices()[0].text,
        "one-more.csv did not open: Octant holds at most 256 recordings at once."
    );
}

#[test]
fn the_same_file_never_opens_twice() {
    let folder = Folder::new("twice");
    let path = folder.file("run.csv", "time,a\n0,1\n");
    let mut state = AppState::default();
    let mut files = files();
    run(
        &mut files,
        &mut state,
        FileCommand::Open(vec![path.clone(), path.clone()]),
    );
    run(&mut files, &mut state, FileCommand::Open(vec![path]));
    assert_eq!(state.sources().len(), 1);
    assert_eq!(state.notices().len(), 2);
    assert!(state.notices()[0].text.ends_with("it is already open."));
}

#[test]
fn a_file_is_known_again_through_another_path() {
    let folder = Folder::new("two-paths");
    let path = folder.file("run.csv", "time,a\n0,1\n");
    let canonical = path.canonicalize().unwrap();
    let mut state = AppState::default();
    let mut files = files();
    // While the first is loading, and once it is open.
    let both = vec![path.clone(), canonical.clone()];
    run(&mut files, &mut state, FileCommand::Open(both));
    run(&mut files, &mut state, FileCommand::Open(vec![path]));
    assert_eq!(state.sources().len(), 1);
    assert_eq!(state.sources()[0].path(), Some(canonical.as_path()));
    assert_eq!(state.notices().len(), 2);
    let said = |notice: &crate::state::Notice| notice.text.ends_with("it is already open.");
    assert!(state.notices().iter().all(said));
}

#[test]
fn no_frame_waits_for_a_drive_that_does_not_answer() {
    let folder = Folder::new("slow-drive");
    let slow = folder.file("slow.csv", "time,a\n0,1\n");
    let mut state = AppState::default();
    let mut files = files();
    let context = egui::Context::default();
    let (answer, drive) = std::sync::mpsc::channel::<()>();
    let given = slow.clone();
    let find = move || {
        let _ = drive.recv();
        import::check(&given)
    };
    files.start_file((slow, "slow".to_owned()), find, &mut state, &context);
    files.poll(&mut state);
    assert_eq!(
        state.opening()[0].file,
        "slow.csv",
        "it is said to be opening"
    );
    assert!(state.sources().is_empty() && state.notices().is_empty());
    answer.send(()).unwrap();
    crate::tests::wait_until("the file to open", || {
        files.poll(&mut state);
        let open = state.sources().first().map(|_| ());
        open.ok_or("not open yet".to_owned())
    });
}

#[test]
fn files_with_the_same_name_get_distinct_sources() {
    let folder = Folder::new("names");
    std::fs::create_dir_all(folder.0.join("b")).unwrap();
    let first = folder.file("run.csv", "time,a\n0,1\n");
    let second = folder.file("b/run.csv", "time,a\n0,1\n");
    let mut state = AppState::default();
    run(
        &mut files(),
        &mut state,
        FileCommand::Open(vec![first, second]),
    );
    let names: Vec<_> = state.sources().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.len(), 2);
    assert!(
        names.contains(&"run") && names.contains(&"run_2"),
        "{names:?}"
    );
}

#[test]
fn folders_other_types_and_missing_files_are_refused() {
    let folder = Folder::new("refused");
    let image = folder.file("photo.png", "not a recording");
    let missing = folder.0.join("gone.csv");
    let mut state = AppState::default();
    run(
        &mut files(),
        &mut state,
        FileCommand::Open(vec![folder.0.clone(), image, missing]),
    );
    assert!(state.sources().is_empty());
    let texts: Vec<_> = state.notices().iter().map(|n| n.text.as_str()).collect();
    assert!(
        texts[0].ends_with("it is a folder; open the files inside it."),
        "{texts:?}"
    );
    assert!(texts[1].starts_with("photo.png did not open: Octant opens CSV"));
    assert!(texts[2].starts_with("gone.csv did not open: it could not be read"));
}

#[test]
fn a_file_without_a_recording_says_why() {
    let folder = Folder::new("empty");
    let path = folder.file("empty.csv", "");
    let mut state = AppState::default();
    run(&mut files(), &mut state, FileCommand::Open(vec![path]));
    assert!(state.sources().is_empty());
    assert_eq!(
        state.notices()[0].text,
        "empty.csv did not open: the file has no header line."
    );
}

#[test]
fn extensions_are_matched_without_case() {
    let folder = Folder::new("case");
    let path = folder.file("RUN.CSV", "time,a\n0,1\n");
    let mut state = AppState::default();
    run(&mut files(), &mut state, FileCommand::Open(vec![path]));
    assert_eq!(state.sources().len(), 1);
}

#[test]
fn choosing_files_opens_what_the_picker_returns_and_cancel_does_nothing() {
    let folder = Folder::new("picker");
    let path = folder.file("picked.tsv", "time\ta\n0\t1\n");
    let mut state = AppState::default();
    let mut files = Files::with_picker(Box::new(move |_| Some(vec![path.clone()])));
    run(&mut files, &mut state, FileCommand::ChooseFiles);
    assert_eq!(state.sources()[0].file, "picked.tsv");

    let mut cancelled = Files::with_picker(Box::new(|_| None));
    run(&mut cancelled, &mut state, FileCommand::ChooseFiles);
    assert_eq!(state.sources().len(), 1);
    assert!(state.notices().is_empty());
}
