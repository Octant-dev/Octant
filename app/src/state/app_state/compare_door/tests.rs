//! # Compare Door Tests
//!
//! The intent `Compare` in the reducer: the plots it opens, the dashed trace
//! of the second source, the derived source and its differences, the jobs
//! that compute them and what a result, a change of offset and a removed
//! source do to them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/compare_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-06 |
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
//! | Uses | [`super`] (the compare door), [`AppState`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::app_state::testing::{channel_id as id, open};
use crate::state::difference::{DifferenceResult, Status, DERIVED};
use crate::state::{AppState, Intent, LoadEvent, LoadId, NoticeLevel};
use octant_origin::{compute, Channel};
use std::path::PathBuf;

/// Two sources, `a` and `b`, with the number channel `p`; `a` also has `q`.
fn two() -> AppState {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_ms,p,q\n0,1,5\n10,2,6\n20,3,7\n");
    open(&mut state, 2, "b", "time_ms,p\n0,0.5\n10,1.5\n20,2.5\n");
    state
}

fn compare(a: &str, b: &str) -> Intent {
    Intent::Compare {
        a: a.to_owned(),
        b: b.to_owned(),
    }
}

fn plots_holding(state: &AppState, channel: &str) -> usize {
    state
        .views()
        .iter()
        .filter_map(|view| view.kind.plot())
        .filter(|plot| plot.channels.contains(&id(channel)))
        .count()
}

#[test]
fn a_comparison_opens_the_channels_in_common_and_their_difference() {
    let mut state = two();
    let views = state.views().iter().count();
    state.apply(compare("a", "b"));
    // One plot of the channel the two have (A and B together), one for the
    // difference; `q` is only in A and is left out of both.
    assert_eq!(state.views().iter().count(), views + 2);
    assert_eq!(
        plots_holding(&state, "a/p"),
        2,
        "the first plot and the new one"
    );
    assert!(state
        .views()
        .iter()
        .filter_map(|view| view.kind.plot())
        .any(|plot| plot.channels == [id("a/p"), id("b/p")]));
    assert!(state
        .views()
        .iter()
        .filter_map(|view| view.kind.plot())
        .any(|plot| plot.channels == [id("derived/p_diff")]));
    assert!(state.display(&id("b/p")).unwrap().dashed, "B is dashed");
    assert!(!state.display(&id("a/p")).unwrap().dashed, "A is not");
    assert_eq!(state.channel(&id("derived/p_diff")).unwrap().len(), 0);
}

#[test]
fn the_derived_source_holds_the_differences_and_says_what_they_are() {
    let mut state = two();
    state.apply(compare("a", "b"));
    let derived = state
        .sources()
        .iter()
        .find(|source| source.is_derived())
        .unwrap();
    assert_eq!(derived.name, DERIVED);
    assert_eq!(derived.file, "a.csv \u{2212} b.csv");
    assert!(derived.path().is_none() && derived.run.is_none() && derived.offset_ns == 0);
    assert_eq!(state.differences().len(), 1);
    assert_eq!(state.differences()[0].id, id("derived/p_diff"));
    assert_eq!(state.differences()[0].status, Status::Computing);
    assert_eq!(state.differences_running(), 1);
    // It is not a recording that counts towards the room for opening files.
    assert_eq!(state.recordings_held(), 2);
}

#[test]
fn sources_with_nothing_in_common_open_nothing_and_say_so() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_ms,p\n0,1\n10,2\n");
    open(&mut state, 2, "b", "time_ms,x\n0,1\n10,2\n");
    let views = state.views().iter().count();
    state.apply(compare("a", "b"));
    assert_eq!(state.views().iter().count(), views);
    assert!(state.sources().iter().all(|source| !source.is_derived()));
    let notice = state.notices().last().unwrap();
    assert_eq!(notice.level, NoticeLevel::Info);
    assert!(
        notice.text.contains("no channel in common"),
        "{}",
        notice.text
    );
}

#[test]
fn a_source_is_not_compared_with_itself_or_with_the_derived_source() {
    let mut state = two();
    state.apply(compare("a", "a"));
    assert!(state.differences().is_empty());
    state.apply(compare("a", "b"));
    state.apply(compare("a", DERIVED));
    assert_eq!(state.differences().len(), 1);
}

#[test]
fn a_job_has_snapshots_of_the_channels_and_the_offsets_and_is_taken_once() {
    let mut state = two();
    state.apply(Intent::SetOffset {
        source: "b".to_owned(),
        offset_ns: 4_000_000,
    });
    state.apply(compare("a", "b"));
    let jobs = state.take_difference_jobs();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].target, id("derived/p_diff"));
    assert_eq!(jobs[0].a.id(), &id("a/p"));
    assert_eq!(jobs[0].b.id(), &id("b/p"));
    assert_eq!((jobs[0].a_offset_ns, jobs[0].b_offset_ns), (0, 4_000_000));
    assert!(state.take_difference_jobs().is_empty(), "taken once");
    // The job's channels are the sources' own chunks, not copies of them.
    for (job, name) in [(&jobs[0].a, "a/p"), (&jobs[0].b, "b/p")] {
        let held = state.channel(&id(name)).unwrap();
        assert!(job.times().shares_storage(&held.times()), "{name}");
        assert_eq!(job.times(), held.times());
    }
}

/// A source `name` with the one channel `x` of `samples` samples, a thousand
/// a second.
#[allow(clippy::cast_possible_wrap, reason = "a test of ten million samples")]
fn big_source(name: &str, samples: usize) -> crate::state::Source {
    let times = (0..samples).map(|n| octant_origin::Timestamp::from_nanos(n as i64 * 1_000_000));
    let channel = Channel::float(
        id(&format!("{name}/x")),
        times.map(|time| (time, time.as_nanos() as f64)),
    );
    let facts = crate::state::RecordingFacts {
        device: None,
        source: name.to_owned(),
        description: String::new(),
        version: String::new(),
        started: 0,
        connections: 1,
        ended_cleanly: true,
        tail: 0,
        lost: 0,
        out_of_order: 0,
        rejected: 0,
        left_out_channels: 0,
    };
    crate::state::Source::from_recording(
        name.to_owned(),
        format!("{name}.octrec"),
        PathBuf::from(format!("/data/{name}.octrec")),
        0,
        vec![channel],
        facts,
    )
}

#[test]
fn taking_a_job_of_ten_million_samples_takes_a_snapshot_not_a_copy() {
    let mut state = AppState::default();
    for (n, name) in [(1, "a"), (2, "b")] {
        state.receive(LoadEvent::Started {
            id: LoadId(n),
            name: name.to_owned(),
            file: format!("{name}.octrec"),
            path: PathBuf::from(format!("/data/{name}.octrec")),
        });
        state.receive(LoadEvent::Finished {
            id: LoadId(n),
            result: Ok(Box::new(big_source(name, 10_000_000))),
        });
    }
    for channel in state.sources().iter().flat_map(|source| &source.channels) {
        let _ = (channel.numeric(), channel.gaps());
    }
    state.apply(compare("a", "b"));
    // The quickest of a few, each asked for by a new offset: a busy computer
    // may stop the test in the middle of one.
    let mut taken = std::time::Duration::MAX;
    for offset_ns in 1..=5 {
        let begun = std::time::Instant::now();
        let jobs = state.take_difference_jobs();
        taken = taken.min(begun.elapsed());
        assert_eq!(jobs.len(), 1);
        assert!(jobs[0]
            .a
            .times()
            .shares_storage(&state.channel(&id("a/x")).unwrap().times()));
        let source = "b".to_owned();
        state.apply(Intent::SetOffset { source, offset_ns });
    }
    println!("a job of two 10 000 000-sample channels taken in {taken:?}");
    // Under a millisecond when the machine is quiet; the margin is wide for
    // one that is not, and a copy of 10 million samples is far above it.
    assert!(
        taken < std::time::Duration::from_millis(20),
        "taking the job took {taken:?}"
    );
}

#[test]
fn a_result_fills_the_channel_and_a_result_of_an_older_job_is_dropped() {
    let mut state = two();
    state.apply(compare("a", "b"));
    let first = state.take_difference_jobs().remove(0);
    // The offset changes while the first job runs: a newer job is started.
    state.apply(Intent::SetOffset {
        source: "b".to_owned(),
        offset_ns: 10_000_000,
    });
    let second = state.take_difference_jobs().remove(0);
    assert!(second.generation > first.generation);
    let late = first.run(compute::difference);
    state.receive_difference(late);
    assert_eq!(
        state.differences()[0].status,
        Status::Computing,
        "out of date"
    );
    assert_eq!(state.channel(&id("derived/p_diff")).unwrap().len(), 0);
    state.receive_difference(second.run(compute::difference));
    assert_eq!(state.differences()[0].status, Status::Ready);
    let channel = state.channel(&id("derived/p_diff")).unwrap();
    assert_eq!(channel.len(), 3);
    assert_eq!(state.differences_running(), 0);
}

#[test]
fn a_failed_job_says_so_and_leaves_the_channel_empty() {
    let mut state = two();
    state.apply(compare("a", "b"));
    let job = state.take_difference_jobs().remove(0);
    state.receive_difference(DifferenceResult {
        target: job.target,
        generation: job.generation,
        channel: Err("out of memory".to_owned()),
    });
    assert!(
        matches!(&state.differences()[0].status, Status::Failed(why) if why == "out of memory")
    );
    assert!(state
        .notices()
        .last()
        .unwrap()
        .text
        .contains("out of memory"));
}

#[test]
fn a_change_of_offset_of_either_source_computes_the_differences_again() {
    let mut state = two();
    state.apply(compare("a", "b"));
    let job = state.take_difference_jobs().remove(0);
    state.receive_difference(job.run(compute::difference));
    assert_eq!(state.differences_running(), 0);
    for source in ["b", "a"] {
        state.apply(Intent::SetOffset {
            source: source.to_owned(),
            offset_ns: 5_000_000,
        });
        assert_eq!(state.differences_running(), 1, "{source} moved");
        let job = state.take_difference_jobs().remove(0);
        state.receive_difference(job.run(compute::difference));
        assert_eq!(state.differences_running(), 0);
    }
}

#[test]
fn removing_the_second_source_takes_the_difference_with_it_and_says_so() {
    let mut state = two();
    state.apply(compare("a", "b"));
    state.apply(Intent::RemoveSource("b".to_owned()));
    assert!(state.differences().is_empty());
    assert!(state.sources().iter().all(|source| !source.is_derived()));
    assert!(state.channel(&id("derived/p_diff")).is_none());
    assert_eq!(plots_holding(&state, "derived/p_diff"), 0);
    assert!(state.take_difference_jobs().is_empty());
    let text: Vec<&str> = state.notices().iter().map(|n| n.text.as_str()).collect();
    assert!(
        text.iter().any(|text| text.contains("went with b.csv")),
        "{text:?}"
    );
}

#[test]
fn removing_the_first_source_does_the_same_and_the_channel_index_holds() {
    let mut state = two();
    open(&mut state, 3, "c", "time_ms,p\n0,0\n10,1\n");
    state.apply(compare("a", "b"));
    state.apply(compare("c", "b"));
    assert_eq!(state.differences().len(), 2);
    assert_eq!(state.differences()[1].id, id("derived/p_diff_2"));
    state.apply(Intent::RemoveSource("a".to_owned()));
    assert_eq!(state.differences().len(), 1);
    assert_eq!(state.differences()[0].id, id("derived/p_diff_2"));
    // The channels that stay are found where they are.
    for name in ["b/p", "c/p", "derived/p_diff_2"] {
        assert!(state.channel(&id(name)).is_some(), "{name}");
    }
}

#[test]
fn removing_the_derived_source_forgets_every_difference() {
    let mut state = two();
    state.apply(compare("a", "b"));
    state.apply(Intent::RemoveSource(DERIVED.to_owned()));
    assert!(state.differences().is_empty());
    assert!(state.take_difference_jobs().is_empty());
    assert_eq!(plots_holding(&state, "derived/p_diff"), 0);
    assert!(state.saved_differences().is_empty());
}

#[test]
fn comparing_the_same_pair_again_makes_no_second_difference() {
    let mut state = two();
    state.apply(compare("a", "b"));
    state.apply(compare("a", "b"));
    assert_eq!(state.differences().len(), 1);
    assert_eq!(state.sources().iter().filter(|s| s.is_derived()).count(), 1);
}

#[test]
fn the_derived_source_has_no_offset_no_run_and_is_never_marked() {
    let mut state = two();
    state.apply(compare("a", "b"));
    state.apply(Intent::SetOffset {
        source: DERIVED.to_owned(),
        offset_ns: 5,
    });
    state.apply(Intent::SetRunDetails {
        source: DERIVED.to_owned(),
        operator: "Ana".to_owned(),
        notes: String::new(),
    });
    let derived = state.sources().iter().find(|s| s.is_derived()).unwrap();
    assert_eq!((derived.offset_ns, derived.run.is_none()), (0, true));
    // The difference plot is the active one, and a mark still goes to a file.
    let plot = state
        .views()
        .iter()
        .find(|view| {
            view.kind
                .plot()
                .is_some_and(|p| p.channels == [id("derived/p_diff")])
        })
        .map(|view| view.id)
        .unwrap();
    state.apply(Intent::SetActiveView(plot));
    assert!(!matches!(
        state.mark_plan(),
        super::super::MarkPlan::OnFile { ref source, .. } if source == DERIVED
    ));
}

#[test]
fn the_sources_chosen_for_a_comparison_keep_the_order_they_were_chosen_in() {
    let mut state = two();
    for name in ["b", "a"] {
        state.apply(Intent::ToggleSourceSelected(name.to_owned()));
    }
    assert_eq!(state.selected_sources(), ["b", "a"]);
    state.apply(Intent::ToggleSourceSelected("b".to_owned()));
    assert_eq!(state.selected_sources(), ["a"]);
    state.apply(Intent::ToggleSourceSelected("nobody".to_owned()));
    assert_eq!(state.selected_sources(), ["a"]);
    state.apply(Intent::RemoveSource("a".to_owned()));
    assert!(
        state.selected_sources().is_empty(),
        "a removed source is not chosen"
    );
}

#[test]
fn only_channels_of_the_same_kind_are_in_common() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_ms,p,m\n0,1,x\n10,2,y\n");
    open(&mut state, 2, "b", "time_ms,p,m\n0,1,0.5\n10,2,0.7\n");
    let _: Channel = state.channel(&id("a/m")).unwrap().clone();
    state.apply(compare("a", "b"));
    // `p` is in common; `m` is text in A and a number in B.
    assert_eq!(state.differences().len(), 1);
    assert_eq!(state.differences()[0].a, id("a/p"));
}

/// The CSV text of a source with `columns` number channels `c0`, `c1`, ...
fn wide(columns: usize, base: f64) -> String {
    let header: Vec<String> = (0..columns).map(|n| format!("c{n}")).collect();
    let row = |time: u32| {
        let values: Vec<String> = (0..columns)
            .map(|n| format!("{}", base + f64::from(time) + n as f64))
            .collect();
        format!("{},{}\n", time * 10, values.join(","))
    };
    format!(
        "time_ms,{}\n{}{}{}",
        header.join(","),
        row(0),
        row(1),
        row(2)
    )
}

fn saved(a: &str, b: &str) -> crate::workspace_file::SavedDifference {
    crate::workspace_file::SavedDifference {
        difference: [id(a), id(b)],
        id: None,
    }
}

#[test]
fn ten_thousand_saved_differences_resolve_in_one_pass_and_start_on_a_small_pool() {
    const K: usize = 100;
    let mut state = AppState {
        pending_differences: (0..K)
            .flat_map(|i| (0..K).map(move |j| saved(&format!("a/c{i}"), &format!("b/c{j}"))))
            .collect(),
        ..AppState::default()
    };
    open(&mut state, 1, "a", &wide(K, 0.0));
    assert_eq!(state.pending_differences.len(), K * K, "b is not open yet");
    let began = std::time::Instant::now();
    open(&mut state, 2, "b", &wide(K, 1.0));
    // Quadratic resolution took 14 s here; this is far below any machine's
    // slowness and far above linear.
    assert!(
        began.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(state.differences().len(), K * K);
    assert!(state.pending_differences.is_empty());
    assert!(state
        .notices()
        .iter()
        .all(|n| !n.text.contains("not restored")));
    let ids: std::collections::HashSet<_> = state.differences().iter().map(|d| &d.id).collect();
    assert_eq!(ids.len(), K * K, "every difference has an id of its own");
    // The jobs are taken a few at a time, copied only when taken.
    for round in 0..3 {
        let jobs = state.take_difference_jobs_up_to(4);
        assert_eq!(jobs.len(), 4, "round {round}");
    }
    assert_eq!(
        state.differences_running(),
        K * K,
        "the rest wait, computing"
    );
    assert_eq!(state.difference_queue.len(), K * K - 12, "not yet copied");
}

#[test]
fn saved_differences_that_cannot_be_compared_are_dropped_and_counted_in_one_notice() {
    let mut state = AppState {
        pending_differences: vec![
            saved("a/p", "b/p"),
            saved("a/p", "b/p"),
            saved("b/p", "b/r"),
            saved("a/note", "b/p"),
        ],
        ..AppState::default()
    };
    open(&mut state, 1, "a", "time_ms,p,note\n0,1,x\n10,2,y\n");
    open(&mut state, 2, "b", "time_ms,p,r\n0,1,5\n10,2,6\n");
    assert_eq!(state.differences().len(), 1, "one kept");
    assert_eq!(state.differences()[0].a, id("a/p"));
    let told: Vec<&str> = state
        .notices()
        .iter()
        .map(|notice| notice.text.as_str())
        .filter(|text| text.contains("not restored"))
        .collect();
    assert_eq!(
        told,
        ["3 saved differences were not restored: their channels cannot be compared."]
    );
}

#[test]
fn comparing_two_wide_sources_never_has_more_jobs_than_the_pool_and_matches_a_direct_computation() {
    const COLUMNS: usize = 300;
    let mut state = AppState::default();
    open(&mut state, 1, "a", &wide(COLUMNS, 0.0));
    open(&mut state, 2, "b", &wide(COLUMNS, 1.0));
    state.apply(compare("a", "b"));
    assert_eq!(state.differences().len(), COLUMNS);
    let pool = crate::differences::most_at_once();
    assert!((1..=4).contains(&pool));
    let mut finished = 0;
    loop {
        let jobs = state.take_difference_jobs_up_to(pool);
        assert!(jobs.len() <= pool, "at most the pool's size are copied");
        if jobs.is_empty() {
            break;
        }
        for job in jobs {
            finished += 1;
            state.receive_difference(job.run(compute::difference));
        }
    }
    assert_eq!(finished, COLUMNS);
    assert_eq!(state.differences_running(), 0);
    for at in [0, 149, 299] {
        let ours = state.channel(&state.differences()[at].id).unwrap().clone();
        let direct = compute::difference(
            state.channel(&id(&format!("a/c{at}"))).unwrap(),
            state.channel(&id(&format!("b/c{at}"))).unwrap(),
            0,
        );
        assert_eq!(ours.times(), direct.times());
        assert_eq!(ours.len(), direct.len());
    }
}
