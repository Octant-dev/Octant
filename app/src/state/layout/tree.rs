//! # Layout Tree
//!
//! The panels of one page as a tree: tab groups, and splits that share their
//! area between their children.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/layout/tree.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Node`] | enum | `Split { axis, children, fractions }` or `Tabs { views, active }` |
//! | [`Node::order`], [`Node::contains`] | fn | the views below a node, in reading order; whether a view is one of them |
//! | [`SplitAxis`] | enum | `Row` (children side by side) or `Column` (stacked) |
//! | [`LayoutError`] | enum | which invariant a tree breaks (see [`super`]) |
//! | [`MIN_FRACTION`], [`MAX_CHILDREN`] | const | the smallest share a child of a split may have, and how many children that allows |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ViewId`], [`Views`]; `serde` |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::views::{ViewId, Views};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

/// The smallest share a child of a split may have.
pub(crate) const MIN_FRACTION: f32 = 0.05;
/// Most children one split holds, so every one can have [`MIN_FRACTION`].
pub(super) const MAX_CHILDREN: usize = 20;
/// How far fractions may be from adding up to 1.
const SUM_TOLERANCE: f32 = 1e-4;

/// How a split lays out its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SplitAxis {
    /// Side by side.
    Row,
    /// One above the other.
    Column,
}

/// One node of the layout tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Node {
    /// Children laid out along an axis, each with its share.
    Split {
        /// How the children are laid out.
        #[serde(rename = "split")]
        axis: SplitAxis,
        /// The children, at least two.
        children: Vec<Node>,
        /// Each child's share of the split; adds up to 1.
        fractions: Vec<f32>,
    },
    /// A group of views shown as tabs, one at a time.
    Tabs {
        /// The views, in tab order.
        #[serde(rename = "tabs")]
        views: Vec<ViewId>,
        /// The tab shown.
        active: ViewId,
    },
}

/// An invariant a layout breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LayoutError {
    /// A view is not in the tree.
    Missing(ViewId),
    /// A view is in the tree more than once.
    Repeated(ViewId),
    /// The tree names a view that does not exist.
    Unknown(ViewId),
    /// A tab group has no views.
    EmptyTabs,
    /// A tab group's active view is not one of its views.
    BadActive,
    /// A split has fewer than two children.
    ThinSplit,
    /// A split's fractions are not one per child.
    FractionCount,
    /// A fraction is below [`MIN_FRACTION`] (or not a number).
    SmallFraction,
    /// A split's fractions do not add up to 1.
    FractionSum,
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(id) => write!(f, "view {} is not in the layout", id.0),
            Self::Repeated(id) => write!(f, "view {} is in the layout twice", id.0),
            Self::Unknown(id) => write!(f, "the layout names view {}, which does not exist", id.0),
            Self::EmptyTabs => write!(f, "a tab group is empty"),
            Self::BadActive => write!(f, "a tab group's active view is not in it"),
            Self::ThinSplit => write!(f, "a split has fewer than two children"),
            Self::FractionCount => write!(f, "a split's fractions are not one per child"),
            Self::SmallFraction => write!(f, "a split fraction is too small"),
            Self::FractionSum => write!(f, "a split's fractions do not add up to 1"),
        }
    }
}

impl Node {
    /// Returns every view below this node, in reading order: a tab group's
    /// views in tab order, children in order.
    pub(crate) fn order(&self) -> Vec<ViewId> {
        let mut ids = Vec::new();
        self.collect(&mut ids);
        ids
    }

    /// Returns the view shown by the first panel below this node.
    pub(super) fn first(&self) -> ViewId {
        match self {
            Self::Tabs { active, .. } => *active,
            // A split has children: see the invariants.
            Self::Split { children, .. } => children.first().map_or(ViewId(1), Self::first),
        }
    }

    /// Appends the views below this node to `ids`, in reading order.
    fn collect(&self, ids: &mut Vec<ViewId>) {
        match self {
            Self::Tabs { views, .. } => ids.extend(views),
            Self::Split { children, .. } => {
                for child in children {
                    child.collect(ids);
                }
            }
        }
    }

    /// Returns a tab group of `view` alone.
    pub(super) fn group(view: ViewId) -> Self {
        Self::Tabs {
            views: vec![view],
            active: view,
        }
    }

    /// Returns a tab group of `views` that shows the first; `None` for none.
    pub(super) fn tabs(views: &[ViewId]) -> Option<Self> {
        Some(Self::Tabs {
            active: *views.first()?,
            views: views.to_vec(),
        })
    }

    /// Returns `children` along `axis` with equal shares: one alone is itself,
    /// and none is `None`. A split has at most [`MAX_CHILDREN`].
    pub(super) fn even(axis: SplitAxis, mut children: Vec<Self>) -> Option<Self> {
        if children.len() < 2 {
            return children.pop();
        }
        let share = 1.0 / children.len() as f32;
        Some(Self::Split {
            axis,
            fractions: vec![share; children.len()],
            children,
        })
    }

    /// Returns whether a tab group below this node holds `view`.
    pub(crate) fn contains(&self, view: ViewId) -> bool {
        match self {
            Self::Tabs { views, .. } => views.contains(&view),
            Self::Split { children, .. } => children.iter().any(|child| child.contains(view)),
        }
    }

    /// Checks the invariants below this node, noting every view seen.
    pub(super) fn check(
        &self,
        views: &Views,
        seen: &mut HashSet<ViewId>,
    ) -> Result<(), LayoutError> {
        match self {
            Self::Tabs {
                views: members,
                active,
            } => {
                if members.is_empty() {
                    return Err(LayoutError::EmptyTabs);
                }
                if !members.contains(active) {
                    return Err(LayoutError::BadActive);
                }
                for id in members {
                    if views.get(*id).is_none() {
                        return Err(LayoutError::Unknown(*id));
                    }
                    if !seen.insert(*id) {
                        return Err(LayoutError::Repeated(*id));
                    }
                }
                Ok(())
            }
            Self::Split {
                children,
                fractions,
                ..
            } => {
                if children.len() < 2 {
                    return Err(LayoutError::ThinSplit);
                }
                if fractions.len() != children.len() {
                    return Err(LayoutError::FractionCount);
                }
                if fractions
                    .iter()
                    .any(|f| !f.is_finite() || *f < MIN_FRACTION - SUM_TOLERANCE)
                {
                    return Err(LayoutError::SmallFraction);
                }
                if (fractions.iter().sum::<f32>() - 1.0).abs() > SUM_TOLERANCE {
                    return Err(LayoutError::FractionSum);
                }
                children
                    .iter()
                    .try_for_each(|child| child.check(views, seen))
            }
        }
    }

    /// Returns the tab group holding `view`.
    pub(super) fn group_of_mut(&mut self, view: ViewId) -> Option<&mut Self> {
        match self {
            Self::Tabs { views, .. } => views.contains(&view).then_some(self),
            Self::Split { children, .. } => children
                .iter_mut()
                .find_map(|child| child.group_of_mut(view)),
        }
    }

    /// Adds the group of `view` beside the group holding `beside`, along
    /// `axis`: before it (left or above) when `before`, else after it.
    pub(super) fn add_split(
        &mut self,
        view: ViewId,
        beside: ViewId,
        (axis, before): (SplitAxis, bool),
    ) {
        match self {
            Self::Tabs { views, .. } => {
                if views.contains(&beside) {
                    // The whole tree is this one group: wrap it.
                    let old = std::mem::replace(self, Self::group(view));
                    *self = Self::pair(axis, old, Self::group(view), before);
                }
            }
            Self::Split {
                axis: own,
                children,
                fractions,
            } => {
                let Some(index) = children.iter().position(|child| child.contains(beside)) else {
                    return;
                };
                if !matches!(children[index], Self::Tabs { .. }) {
                    children[index].add_split(view, beside, (axis, before));
                } else if *own == axis {
                    if children.len() < MAX_CHILDREN {
                        let share = fractions[index] / 2.0;
                        let at = if before { index } else { index + 1 };
                        fractions[index] = share;
                        fractions.insert(at, share);
                        children.insert(at, Self::group(view));
                        *fractions = normalized(fractions);
                    }
                } else {
                    let old = std::mem::replace(&mut children[index], Self::group(view));
                    children[index] = Self::pair(axis, old, Self::group(view), before);
                }
            }
        }
    }

    /// Returns a split of `old` and `new` with equal shares, `new` first when
    /// `new_first`.
    fn pair(axis: SplitAxis, old: Self, new: Self, new_first: bool) -> Self {
        let children = if new_first {
            vec![new, old]
        } else {
            vec![old, new]
        };
        Self::Split {
            axis,
            children,
            fractions: vec![0.5, 0.5],
        }
    }

    /// Removes `view` from below this node, collapsing what it empties.
    /// Returns whether this node is now empty.
    pub(super) fn strip(&mut self, view: ViewId) -> bool {
        match self {
            Self::Tabs { views, active } => {
                let Some(position) = views.iter().position(|member| *member == view) else {
                    return false;
                };
                views.remove(position);
                if views.is_empty() {
                    return true;
                }
                if *active == view {
                    *active = views[position.saturating_sub(1)];
                }
                false
            }
            Self::Split {
                children,
                fractions,
                ..
            } => {
                if !children.iter().any(|child| child.contains(view)) {
                    // Not here: leave the node exactly as it is, even a
                    // faulty one (the check will say what is wrong).
                    return false;
                }
                let mut index = 0;
                while index < children.len() {
                    if children[index].strip(view) {
                        children.remove(index);
                        // A file's fractions may not match its children.
                        if index < fractions.len() {
                            fractions.remove(index);
                        }
                    } else {
                        index += 1;
                    }
                }
                match children.len() {
                    0 => true,
                    1 => {
                        let only = children.remove(0);
                        *self = only;
                        false
                    }
                    _ => {
                        if fractions.len() == children.len() {
                            *fractions = normalized(fractions);
                        }
                        false
                    }
                }
            }
        }
    }
}

/// Returns `fractions` raised to [`MIN_FRACTION`] and scaled to add up to 1:
/// children at the minimum keep it, the others share what is left.
pub(super) fn normalized(fractions: &[f32]) -> Vec<f32> {
    let mut fixed = vec![false; fractions.len()];
    let mut result: Vec<f32> = fractions.iter().map(|f| f.max(MIN_FRACTION)).collect();
    // Each pass fixes at least one more child, so this ends within `len`.
    for _ in 0..=fractions.len() {
        let fixed_total: f32 = result
            .iter()
            .zip(&fixed)
            .filter(|(_, fixed)| **fixed)
            .map(|(f, _)| *f)
            .sum();
        let free_total: f32 = result
            .iter()
            .zip(&fixed)
            .filter(|(_, fixed)| !**fixed)
            .map(|(f, _)| *f)
            .sum();
        if free_total <= 0.0 {
            break;
        }
        let scale = (1.0 - fixed_total) / free_total;
        let mut changed = false;
        for (value, is_fixed) in result.iter_mut().zip(fixed.iter_mut()) {
            if *is_fixed {
                continue;
            }
            *value *= scale;
            if *value < MIN_FRACTION {
                *value = MIN_FRACTION;
                *is_fixed = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    result
}
