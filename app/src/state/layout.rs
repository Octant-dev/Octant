//! # Layout
//!
//! Defines [`Layout`], where each view sits: one or more pages, shown one at a
//! time, each a tree of splits and tab groups over [`ViewId`]. Every view is
//! on one page, once. The layout is state (changed through intents) and is
//! saved in the workspace file; drawing the page shown is the dock's business
//! (`ui::regions::workspace`).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/layout.rs` | State | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Layout`] | struct | the pages and which one is shown |
//! | [`Place`] | enum | where a new view goes: a tab beside a view, a split beside it, or a page of its own |
//! | [`Node`], [`SplitAxis`], [`LayoutError`], [`MIN_FRACTION`] | | the tree of one page, from [`tree`] |
//! | [`Layout::arranged`] | fn | the default: one tab group per view, stacked (above 20 views the last group holds the rest as tabs) |
//! | [`Layout::grid`], [`Layout::order`] | fn | a two-column grid of views (at most [`MAX_PANELS`] panels); every view in reading order |
//! | [`Layout::page`], [`Layout::pages`], [`Layout::shown`], [`Layout::front`] | fn | the tree of the page shown; how many pages there are and which one is shown; the view last chosen on it |
//! | [`Layout::turn_to`], [`Layout::show`], [`Layout::add_page`], [`Layout::move_to_page`] | fn | shows a page, or a view's; adds a page; moves a view to another |
//! | [`Layout::check`], [`Layout::contains`] | fn | the invariants, against the views; whether a view is on a page |
//! | [`Layout::add_tab`], [`Layout::add_split`], [`Layout::move_view`], [`Layout::remove`], [`Layout::select`], [`Layout::resize`] | fn | changes; each keeps the invariants |
//! | [`Dock`] | enum | where a dragged view goes on a panel: its tabs, or a new panel at an edge |
//! | [`Layout::drop_views`], [`Layout::as_saved`] | fn | removes views, collapsing the tree (a file's skipped views); the layout without what a file does not keep |
//!
//! ## Invariants
//!
//! - there is a page at least, and one of them is shown;
//! - every view of the [`Views`] is on one page, once, and nothing else is, so
//!   a page is never empty: it goes with its last view;
//! - a `Tabs` is never empty, and its `active` is one of its views;
//! - a `Split` has at least two children and one fraction per child, each at
//!   least [`MIN_FRACTION`], adding up to 1.
//!
//! ## Saved form
//!
//! ```json
//! { "main": { "split": "column", "children": [
//!     { "tabs": [1, 3], "active": 3 },
//!     { "split": "row", "children": [{ "tabs": [2], "active": 2 }, { "tabs": [4], "active": 4 }],
//!       "fractions": [0.5, 0.5] } ],
//!   "fractions": [0.5, 0.5] },
//!   "pages": [ { "tabs": [5], "active": 5 } ] }
//! ```
//!
//! `main` is the first page and `pages` the ones after it, left out when there
//! are none. The page shown is not saved: it is the active view's.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`tree`]; [`ViewId`], [`Views`]; `serde` |
//! | Used by | [`super::AppState`] (owns one, changes it through intents); the workspace file; the dock |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod tree;

use super::views::{ViewId, Views};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use tree::{normalized, MAX_CHILDREN};
pub(crate) use tree::{LayoutError, Node, SplitAxis, MIN_FRACTION};

/// Most panels (tab groups) a grid arrangement makes.
pub(crate) const MAX_PANELS: usize = 6;

/// Where a new view goes, relative to an existing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// As a new tab in the group holding this view.
    Tab(ViewId),
    /// In a new group beside the group holding this view.
    Split(ViewId, SplitAxis),
    /// On a new page, after the one shown.
    Page,
}

/// Where a view dragged onto a panel goes: into the panel's tabs, or into a
/// new panel along one of its edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dock {
    /// A tab of the panel.
    Center,
    /// A new panel at its left.
    Left,
    /// A new panel at its right.
    Right,
    /// A new panel above it.
    Top,
    /// A new panel below it.
    Bottom,
}

impl Dock {
    /// Returns the split an edge makes and whether the new panel comes
    /// first; `None` for the center.
    fn split(self) -> Option<(SplitAxis, bool)> {
        match self {
            Self::Center => None,
            Self::Left => Some((SplitAxis::Row, true)),
            Self::Right => Some((SplitAxis::Row, false)),
            Self::Top => Some((SplitAxis::Column, true)),
            Self::Bottom => Some((SplitAxis::Column, false)),
        }
    }
}

/// One page.
#[derive(Clone, Debug, PartialEq)]
struct Page {
    /// Its panels.
    tree: Node,
    /// The view last chosen on it, which is active again when it is shown.
    chosen: Option<ViewId>,
}

impl From<Node> for Page {
    fn from(tree: Node) -> Self {
        Self { tree, chosen: None }
    }
}

/// Where every view sits: on one of the pages, of which one is shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedLayout", into = "SavedLayout")]
pub(crate) struct Layout {
    /// The pages, in order; never none.
    pages: Vec<Page>,
    /// The place of the page shown; always one of `pages`.
    shown: usize,
}

/// A layout as the workspace file has it.
#[derive(Serialize, Deserialize)]
struct SavedLayout {
    /// The first page.
    main: Node,
    /// The pages after it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pages: Vec<Node>,
}

impl From<SavedLayout> for Layout {
    fn from(saved: SavedLayout) -> Self {
        let trees = std::iter::once(saved.main).chain(saved.pages);
        Self {
            pages: trees.map(Page::from).collect(),
            shown: 0,
        }
    }
}

impl From<Layout> for SavedLayout {
    fn from(layout: Layout) -> Self {
        let mut trees = layout.pages.into_iter().map(|page| page.tree);
        Self {
            // A layout has a page at least.
            main: trees.next().unwrap_or_else(|| Node::group(ViewId(1))),
            pages: trees.collect(),
        }
    }
}

impl From<Node> for Layout {
    /// A layout of one page.
    fn from(tree: Node) -> Self {
        Self {
            pages: vec![tree.into()],
            shown: 0,
        }
    }
}

impl Default for Layout {
    /// One tab group holding the first view.
    fn default() -> Self {
        Self::arranged(&Views::default())
    }
}

impl Layout {
    /// Returns the default arrangement of `views`: one view is one tab group;
    /// several are one tab group each, stacked with equal shares. Above
    /// [`MAX_CHILDREN`] views, the first `MAX_CHILDREN - 1` have a group each
    /// and the last group holds the rest as tabs (as [`Layout::grid`] does), so
    /// every share stays at least [`MIN_FRACTION`].
    pub(crate) fn arranged(views: &Views) -> Self {
        let ids: Vec<ViewId> = views.iter().map(|view| view.id).collect();
        let own = if ids.len() > MAX_CHILDREN {
            MAX_CHILDREN - 1
        } else {
            ids.len()
        };
        let (own, rest) = ids.split_at(own);
        let groups = own.iter().map(|id| Node::group(*id));
        Self::stacked(groups.chain(Node::tabs(rest)).collect())
    }

    /// Returns one page of `rows`, one under the other with equal shares; of the
    /// first view alone when there are none.
    fn stacked(rows: Vec<Node>) -> Self {
        let page = Node::even(SplitAxis::Column, rows);
        page.unwrap_or_else(|| Node::group(ViewId(1))).into()
    }

    /// Returns the layout as a file keeps it: without which page is shown and
    /// what was chosen on each.
    pub(crate) fn as_saved(&self) -> Self {
        SavedLayout::from(self.clone()).into()
    }

    /// Returns the tree of the page shown.
    pub(crate) fn page(&self) -> &Node {
        &self.pages[self.shown].tree
    }

    /// Returns how many pages there are, one at least.
    pub(crate) fn pages(&self) -> usize {
        self.pages.len()
    }

    /// Returns the place of the page shown, from 0.
    pub(crate) fn shown(&self) -> usize {
        self.shown
    }

    /// Returns the view last chosen on the page shown, or the one its first
    /// panel shows.
    pub(crate) fn front(&self) -> ViewId {
        self.pages[self.shown].front()
    }

    /// Shows the page at `page`. Returns whether another one was shown.
    pub(crate) fn turn_to(&mut self, page: usize) -> bool {
        let turns = page < self.pages.len() && page != self.shown;
        if turns {
            self.shown = page;
        }
        turns
    }

    /// Shows the page that holds `view`, as it is.
    pub(crate) fn show(&mut self, view: ViewId) {
        if let Some(page) = self.page_of(view) {
            self.shown = page;
        }
    }

    /// Adds a page of `view` alone after the one shown, and shows it.
    pub(crate) fn add_page(&mut self, view: ViewId) {
        self.shown += 1;
        self.pages.insert(self.shown, Node::group(view).into());
    }

    /// Moves `view` to the page at `page`, as a tab of the panel last used
    /// there, or to a page of its own after the last one when there is no such
    /// page; and shows it. Returns whether it moved: a view alone on its page
    /// does not get another of its own.
    pub(crate) fn move_to_page(&mut self, view: ViewId, page: usize) -> bool {
        let moved = match self.pages.get(page).map(Page::front) {
            Some(front) if self.page_of(view) != Some(page) => {
                self.move_view(view, front, Dock::Center)
            }
            Some(_) => false,
            None => {
                let from = self.page_of(view);
                let alone = from.is_none_or(|from| self.pages[from].tree == Node::group(view));
                let moved = !alone && self.take(view);
                if moved {
                    self.pages.push(Node::group(view).into());
                }
                moved
            }
        };
        if moved {
            self.select(view);
        }
        moved
    }

    /// Returns the place of the page that holds `view`.
    fn page_of(&self, view: ViewId) -> Option<usize> {
        self.pages.iter().position(|page| page.tree.contains(view))
    }

    /// Returns the tab group holding `view`, on any page.
    fn group_of_mut(&mut self, view: ViewId) -> Option<&mut Node> {
        let mut pages = self.pages.iter_mut();
        pages.find_map(|page| page.tree.group_of_mut(view))
    }

    /// Takes `view` out, and its page with it when it was alone there; the
    /// page after it is shown in its place, or the one before the last.
    /// Returns whether it went: the last view of all stays.
    fn take(&mut self, view: ViewId) -> bool {
        let Some(page) = self.page_of(view) else {
            return false;
        };
        let mut tree = self.pages[page].tree.clone();
        if !tree.strip(view) {
            self.pages[page].tree = tree;
            return true;
        }
        if self.pages.len() < 2 {
            return false;
        }
        self.pages.remove(page);
        if page < self.shown || self.shown == self.pages.len() {
            self.shown -= 1;
        }
        true
    }

    /// Returns every view of every page, in reading order (see
    /// [`Node::order`]).
    pub(crate) fn order(&self) -> Vec<ViewId> {
        self.pages
            .iter()
            .flat_map(|page| page.tree.order())
            .collect()
    }

    /// Returns a grid of `views`: two columns and as many rows as needed at
    /// equal shares, one panel per view, a last odd view taking its whole row.
    /// At most [`MAX_PANELS`] panels; further views are tabs in the last one.
    /// No views gives the default arrangement.
    pub(crate) fn grid(views: &[ViewId]) -> Self {
        let own = if views.len() > MAX_PANELS {
            MAX_PANELS - 1
        } else {
            views.len()
        };
        let (own, rest) = views.split_at(own);
        let panels = own.iter().map(|id| Node::group(*id));
        let panels: Vec<Node> = panels.chain(Node::tabs(rest)).collect();
        let rows = panels
            .chunks(2)
            .filter_map(|cells| Node::even(SplitAxis::Row, cells.to_vec()));
        Self::stacked(rows.collect())
    }

    /// Returns whether `view` is on a page.
    pub(crate) fn contains(&self, view: ViewId) -> bool {
        self.page_of(view).is_some()
    }

    /// Checks every invariant against `views`.
    pub(crate) fn check(&self, views: &Views) -> Result<(), LayoutError> {
        let mut seen = HashSet::new();
        for page in &self.pages {
            page.tree.check(views, &mut seen)?;
        }
        match views.iter().find(|view| !seen.contains(&view.id)) {
            Some(view) => Err(LayoutError::Missing(view.id)),
            None => Ok(()),
        }
    }

    /// Adds `view` as a tab in the group holding `beside`, and shows it
    /// there. Changes nothing when `beside` is on no page.
    pub(crate) fn add_tab(&mut self, view: ViewId, beside: ViewId) {
        if let Some(Node::Tabs { views, active }) = self.group_of_mut(beside) {
            views.push(view);
            *active = view;
        }
    }

    /// Adds `view` in a new group beside the group holding `beside`, along
    /// `axis`, taking half of that group's share. Changes nothing when
    /// `beside` is on no page, or the split would be too crowded.
    pub(crate) fn add_split(&mut self, view: ViewId, beside: ViewId, axis: SplitAxis) {
        self.split(view, beside, (axis, false));
    }

    /// [`Layout::add_split`], before the group of `beside` when the second of
    /// `side` says so.
    fn split(&mut self, view: ViewId, beside: ViewId, side: (SplitAxis, bool)) {
        if let Some(page) = self.page_of(beside) {
            self.pages[page].tree.add_split(view, beside, side);
        }
    }

    /// Moves `view` to `dock` of the panel holding `target`: into its tabs
    /// (shown there), or into a new panel along one of its edges. The panel
    /// `view` leaves collapses as [`Layout::remove`] does. A move that would
    /// change nothing, take the only view or crowd a split changes nothing; so
    /// does a view or target on no page. Returns whether it moved.
    pub(crate) fn move_view(&mut self, view: ViewId, target: ViewId, dock: Dock) -> bool {
        if !self.contains(view) || !self.contains(target) {
            return false;
        }
        let group: Vec<ViewId> = match self.group_of_mut(target) {
            Some(Node::Tabs { views, .. }) => views.clone(),
            _ => return false,
        };
        // Dropping a view on its own panel: the panel's other tabs stay put
        // and anchor the move; a panel of one view cannot move beside itself.
        let anchor = if group.contains(&view) {
            if dock == Dock::Center {
                return false;
            }
            match group.iter().find(|other| **other != view) {
                Some(other) => *other,
                None => return false,
            }
        } else {
            target
        };
        let mut trial = self.clone();
        if !trial.take(view) {
            return false;
        }
        match dock.split() {
            None => {
                if let Some(Node::Tabs { views, active }) = trial.group_of_mut(anchor) {
                    views.push(view);
                    *active = view;
                }
            }
            Some(side) => trial.split(view, anchor, side),
        }
        if !trial.contains(view) {
            // A split too crowded to take it.
            return false;
        }
        *self = trial;
        true
    }

    /// Removes `view`: its group goes when it was the last in it, a split
    /// left with one child becomes that child, and a page left with none goes.
    /// The last view stays.
    pub(crate) fn remove(&mut self, view: ViewId) {
        self.drop_views(&[view]);
    }

    /// Removes every view in `ids` the same way. If that would leave no view,
    /// the last one stays.
    pub(crate) fn drop_views(&mut self, ids: &[ViewId]) {
        for id in ids {
            self.take(*id);
        }
    }

    /// Makes `view` the shown tab of its group, and shows its page.
    pub(crate) fn select(&mut self, view: ViewId) {
        if let Some(Node::Tabs { active, .. }) = self.group_of_mut(view) {
            *active = view;
            self.show(view);
            self.pages[self.shown].chosen = Some(view);
        }
    }

    /// Sets the shares of the split at `path` (child indices from the root of
    /// the page shown). Each is raised to [`MIN_FRACTION`] and the whole renormalized. A wrong
    /// path or a wrong length changes nothing.
    pub(crate) fn resize(&mut self, path: &[usize], fractions: &[f32]) {
        let mut node = &mut self.pages[self.shown].tree;
        for index in path {
            match node {
                Node::Split { children, .. } => match children.get_mut(*index) {
                    Some(child) => node = child,
                    None => return,
                },
                Node::Tabs { .. } => return,
            }
        }
        if let Node::Split {
            children,
            fractions: current,
            ..
        } = node
        {
            if fractions.len() == children.len() && fractions.iter().all(|f| f.is_finite()) {
                *current = normalized(fractions);
            }
        }
    }
}

impl Page {
    /// Returns the view last chosen on the page, or the one its first panel
    /// shows.
    fn front(&self) -> ViewId {
        self.chosen
            .filter(|view| self.tree.contains(*view))
            .unwrap_or_else(|| self.tree.first())
    }
}

#[cfg(test)]
mod tests;
