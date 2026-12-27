//! # Layout: Tests
//!
//! The invariants of the layout, for each change and for long random sequences
//! of them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/layout/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the default and the grid; tabs, splits, moves, removals and pages; the saved form; what the check says of a broken tree |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Layout`], [`Views`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::views::{PlotView, ViewKind};

fn id(n: u64) -> ViewId {
    ViewId(n)
}

/// `count` plots, as `Views`, and their arranged layout.
fn setup(count: usize) -> (Views, Layout) {
    let mut views = Views::default();
    for _ in 1..count {
        views.add(ViewKind::Plot(PlotView::default())).unwrap();
    }
    let layout = Layout::arranged(&views);
    (views, layout)
}

fn assert_ok(layout: &Layout, views: &Views) {
    assert_eq!(layout.check(views), Ok(()), "{layout:?}");
}

#[test]
fn the_default_arrangement_holds_its_invariants_for_every_count() {
    let mut views = Views::default();
    for count in 1..=crate::state::views::MAX_VIEWS {
        if count > 1 {
            views.add(ViewKind::Plot(PlotView::default())).unwrap();
        }
        let layout = Layout::arranged(&views);
        assert_eq!(layout.check(&views), Ok(()), "{count} views");
    }
}

#[test]
fn the_default_is_one_group_or_a_stack_of_groups() {
    let (views, layout) = setup(1);
    assert_eq!(*layout.page(), Node::group(id(1)));
    assert_ok(&layout, &views);
    let (views, layout) = setup(3);
    let Node::Split {
        axis,
        children,
        fractions,
    } = layout.page()
    else {
        panic!("a stack");
    };
    assert_eq!(
        (*axis, children.len(), fractions.len()),
        (SplitAxis::Column, 3, 3)
    );
    assert_ok(&layout, &views);
}

#[test]
fn a_tab_joins_the_group_and_is_shown() {
    let (mut views, mut layout) = setup(2);
    let third = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    layout.add_tab(third, id(1));
    assert_ok(&layout, &views);
    let Node::Split { children, .. } = layout.page() else {
        panic!("still a stack");
    };
    assert_eq!(
        children[0],
        Node::Tabs {
            views: vec![id(1), third],
            active: third
        }
    );
}

#[test]
fn the_pages_are_saved_after_the_first_and_a_page_alone_as_before() {
    let (mut views, mut layout) = setup(2);
    let one = serde_json::to_value(&layout).unwrap();
    assert!(one.get("pages").is_none(), "{one}");
    let new = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    layout.add_page(new);
    layout.select(new);
    let saved = serde_json::to_value(&layout).unwrap();
    assert_eq!(saved["main"], one["main"]);
    assert_eq!(saved["pages"][0]["tabs"][0], 3);
    let read: Layout = serde_json::from_value(saved).unwrap();
    assert_ok(&read, &views);
    assert_ne!(read, layout, "the page shown is not saved");
    assert_eq!(read, layout.as_saved());
    assert_eq!((read.shown(), read.pages()), (0, 2));
}

#[test]
fn a_split_along_the_parents_axis_joins_it_and_halves_the_share() {
    let (mut views, mut layout) = setup(2);
    let third = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    layout.add_split(third, id(1), SplitAxis::Column);
    assert_ok(&layout, &views);
    let Node::Split {
        children,
        fractions,
        ..
    } = layout.page()
    else {
        panic!("a stack");
    };
    assert_eq!(children.len(), 3, "joined the parent split");
    assert!((fractions[0] - 0.25).abs() < 1e-4 && (fractions[1] - 0.25).abs() < 1e-4);
    assert!((fractions[2] - 0.5).abs() < 1e-4);
}

#[test]
fn a_split_across_the_parents_axis_wraps_the_group() {
    let (mut views, mut layout) = setup(2);
    let third = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    layout.add_split(third, id(1), SplitAxis::Row);
    assert_ok(&layout, &views);
    let Node::Split { children, .. } = layout.page() else {
        panic!("a stack");
    };
    assert_eq!(children.len(), 2, "the stack still has two children");
    assert!(matches!(
        &children[0],
        Node::Split {
            axis: SplitAxis::Row,
            ..
        }
    ));
}

#[test]
fn splitting_the_only_group_makes_a_split() {
    let (mut views, mut layout) = setup(1);
    let second = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    layout.add_split(second, id(1), SplitAxis::Row);
    assert_ok(&layout, &views);
    assert!(matches!(
        *layout.page(),
        Node::Split {
            axis: SplitAxis::Row,
            ..
        }
    ));
}

#[test]
fn removing_down_to_one_view_collapses_to_a_group() {
    let (mut views, mut layout) = setup(3);
    for gone in [id(2), id(3)] {
        views.remove(gone);
        layout.remove(gone);
        assert_ok(&layout, &views);
    }
    assert_eq!(*layout.page(), Node::group(id(1)));
    layout.remove(id(1));
    assert_eq!(*layout.page(), Node::group(id(1)), "the last view stays");
}

#[test]
fn removing_a_tab_picks_a_neighbour_and_keeps_the_group() {
    let (mut views, mut layout) = setup(1);
    let second = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    let third = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    layout.add_tab(second, id(1));
    layout.add_tab(third, id(1));
    views.remove(second);
    layout.remove(second);
    assert_ok(&layout, &views);
    assert_eq!(
        *layout.page(),
        Node::Tabs {
            views: vec![id(1), third],
            active: third
        }
    );
    layout.select(id(1));
    assert_eq!(
        *layout.page(),
        Node::Tabs {
            views: vec![id(1), third],
            active: id(1)
        }
    );
}

#[test]
fn resizing_clamps_renormalizes_and_ignores_a_bad_path() {
    let (views, mut layout) = setup(3);
    layout.resize(&[], &[0.98, 0.01, 0.01]);
    assert_ok(&layout, &views);
    let Node::Split { fractions, .. } = layout.page() else {
        panic!("a stack");
    };
    assert!((fractions[1] - MIN_FRACTION).abs() < 1e-4, "{fractions:?}");
    let before = layout.clone();
    layout.resize(&[5], &[0.5, 0.5]);
    layout.resize(&[0], &[0.5, 0.5]);
    layout.resize(&[], &[0.5, 0.5]);
    layout.resize(&[], &[f32::NAN, 0.5, 0.5]);
    assert_eq!(layout, before, "wrong path, a group, wrong length, NaN");
}

#[test]
fn the_check_names_what_is_wrong() {
    let (views, layout) = setup(2);
    let mut broken = layout.clone();
    broken.pages[0].tree = Node::group(id(1));
    assert_eq!(broken.check(&views), Err(LayoutError::Missing(id(2))));
    broken.pages[0].tree = Node::Tabs {
        views: vec![id(1), id(1), id(2)],
        active: id(1),
    };
    assert_eq!(broken.check(&views), Err(LayoutError::Repeated(id(1))));
    broken.pages[0].tree = Node::Tabs {
        views: vec![id(1), id(9)],
        active: id(1),
    };
    assert_eq!(broken.check(&views), Err(LayoutError::Unknown(id(9))));
    broken.pages[0].tree = Node::Tabs {
        views: Vec::new(),
        active: id(1),
    };
    assert_eq!(broken.check(&views), Err(LayoutError::EmptyTabs));
    broken.pages[0].tree = Node::Tabs {
        views: vec![id(1)],
        active: id(2),
    };
    assert_eq!(broken.check(&views), Err(LayoutError::BadActive));
    for (children, fractions, error) in [
        (vec![Node::group(id(1))], vec![1.0], LayoutError::ThinSplit),
        (
            vec![Node::group(id(1)), Node::group(id(2))],
            vec![1.0],
            LayoutError::FractionCount,
        ),
        (
            vec![Node::group(id(1)), Node::group(id(2))],
            vec![0.01, 0.99],
            LayoutError::SmallFraction,
        ),
        (
            vec![Node::group(id(1)), Node::group(id(2))],
            vec![0.4, 0.3],
            LayoutError::FractionSum,
        ),
    ] {
        broken.pages[0].tree = Node::Split {
            axis: SplitAxis::Row,
            children,
            fractions,
        };
        assert_eq!(broken.check(&views), Err(error));
    }
}

/// A small deterministic generator, so a failing seed can be replayed.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % below
    }
}

/// The views of each group, in reading order: the shape of a tree.
fn groups(node: &Node) -> Vec<Vec<u64>> {
    match node {
        Node::Tabs { views, .. } => vec![views.iter().map(|view| view.0).collect()],
        Node::Split { children, .. } => children.iter().flat_map(groups).collect(),
    }
}

#[test]
fn a_view_moves_to_each_edge_of_another_panel_and_into_its_tabs() {
    for (dock, axis, shape) in [
        (Dock::Left, SplitAxis::Row, vec![vec![2], vec![1]]),
        (Dock::Right, SplitAxis::Row, vec![vec![1], vec![2]]),
        (Dock::Top, SplitAxis::Column, vec![vec![2], vec![1]]),
        (Dock::Bottom, SplitAxis::Column, vec![vec![1], vec![2]]),
    ] {
        // Plot 2 starts as a tab of plot 1's panel and is dragged out.
        let (views, mut layout) = setup(1);
        let mut views = views;
        let two = views.add(ViewKind::Plot(PlotView::default())).unwrap();
        layout.add_tab(two, id(1));
        assert!(layout.move_view(two, id(1), dock), "{dock:?}");
        assert_ok(&layout, &views);
        assert_eq!(groups(layout.page()), shape, "{dock:?}");
        assert!(matches!(layout.page(), Node::Split { axis: a, .. } if *a == axis));
    }
    // Into another panel's tabs: the panel it left collapses.
    let (views, mut layout) = setup(3);
    assert!(layout.move_view(id(3), id(1), Dock::Center));
    assert_ok(&layout, &views);
    assert_eq!(groups(layout.page()), vec![vec![1, 3], vec![2]]);
    assert!(
        matches!(layout.page(), Node::Split { children, .. } if matches!(&children[0], Node::Tabs { active, .. } if *active == id(3)))
    );
}

#[test]
fn a_move_that_changes_nothing_or_breaks_the_tree_is_refused() {
    let (views, mut layout) = setup(2);
    let before = layout.clone();
    // A panel of one view cannot move beside itself or into itself.
    assert!(!layout.move_view(id(1), id(1), Dock::Left));
    assert!(!layout.move_view(id(1), id(1), Dock::Center));
    // A view or target not in the tree.
    assert!(!layout.move_view(id(9), id(1), Dock::Left));
    assert!(!layout.move_view(id(1), id(9), Dock::Left));
    assert_eq!(layout, before);
    assert_ok(&layout, &views);
    // A crowded split takes no more.
    let (views, mut layout) = setup(MAX_CHILDREN);
    let mut views = views;
    let extra = views.add(ViewKind::Plot(PlotView::default())).unwrap();
    layout.add_tab(extra, id(1));
    let crowded = layout.clone();
    let axis = match layout.page() {
        Node::Split { axis, .. } => *axis,
        Node::Tabs { .. } => SplitAxis::Column,
    };
    let along = if axis == SplitAxis::Column {
        Dock::Bottom
    } else {
        Dock::Right
    };
    assert!(!layout.move_view(extra, id(2), along));
    assert_eq!(layout, crowded);
    assert_ok(&layout, &views);
}

#[test]
fn random_sequences_keep_every_invariant() {
    for seed in 0..1_000_u64 {
        let mut random = Lcg(seed);
        let (mut views, mut layout) = setup(1 + random.next(3));
        for step in 0..40 {
            let ids: Vec<ViewId> = views.iter().map(|view| view.id).collect();
            let target = ids[random.next(ids.len())];
            match random.next(6) {
                0 | 1 if ids.len() < 12 => {
                    let new = views.add(ViewKind::Plot(PlotView::default())).unwrap();
                    if random.next(2) == 0 {
                        layout.add_tab(new, target);
                    } else if random.next(3) == 0 {
                        layout.add_page(new);
                    } else {
                        let axis = if random.next(2) == 0 {
                            SplitAxis::Row
                        } else {
                            SplitAxis::Column
                        };
                        layout.add_split(new, target, axis);
                    }
                }
                2 => {
                    views.remove(target);
                    layout.remove(target);
                }
                3 if random.next(2) == 0 => {
                    let moved = ids[random.next(ids.len())];
                    let dock = [
                        Dock::Center,
                        Dock::Left,
                        Dock::Right,
                        Dock::Top,
                        Dock::Bottom,
                    ][random.next(5)];
                    layout.move_view(moved, target, dock);
                }
                3 => layout.select(target),
                4 => {
                    layout.move_to_page(target, random.next(4));
                    layout.turn_to(random.next(4));
                }
                _ => {
                    let path: Vec<usize> = (0..random.next(3)).map(|_| random.next(3)).collect();
                    let fractions: Vec<f32> = (0..random.next(5))
                        .map(|_| f32::from(u8::try_from(random.next(100)).unwrap()) / 50.0)
                        .collect();
                    layout.resize(&path, &fractions);
                }
            }
            assert_eq!(
                layout.check(&views),
                Ok(()),
                "seed {seed}, step {step}: {layout:?}"
            );
            assert!(layout.shown() < layout.pages(), "seed {seed}, step {step}");
            assert!(layout.page().contains(layout.front()));
        }
    }
}
