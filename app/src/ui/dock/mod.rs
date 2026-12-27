//! # Dock
//!
//! Draws the layout tree ([`crate::state::Layout`]) in the central area:
//! splits with draggable dividers, and tab groups, each a panel with a tab
//! bar over the content of its active view. The dock owns the panels'
//! frames; each view draws only its own content (see [`crate::ui::views`]).
//! Which panel is maximized is UI-only state in egui memory and is not
//! saved.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/dock/mod.rs` | UI dock | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the layout in an area, and the notices over its top-right corner |
//! | [`arrange`] | fn | the panels' and dividers' rectangles for a tree in an area: plain functions of rectangles |
//! | [`Panel`], [`Divider`], [`Arranged`] | types | what [`arrange`] returns |
//! | [`TAB_BAR_HEIGHT`], [`DIVIDER_BAND`] | const | a tab bar's height; a divider's hit band |
//! | [`divider`], [`drag`], [`tabs`] | modules | a divider's drawing and dragging; moving a view by dragging its tab; a tab bar |
//!
//! ```text
//! ┌ Plot 1 │ Plot 3 │ + ───────────── ▢ ⋯ ┐│┌ Plot 2 │ + ──────────── ▢ ⋯ ┐
//! │ panel content (the active tab's view)  │││ panel content                │
//! └────────────────────────────────────────┘│└──────────────────────────────┘
//!                                    divider ┘ (6 pt band, 1 pt line)
//! ```
//!
//! Dragging a tab moves its view: into another panel's tabs, or into a new
//! panel along one of its edges, with a preview of where it goes (see
//! [`drag`]). Maximizing a panel (its ▢ button, or double-clicking its tab) lets it
//! fill the dock; the same again, or Escape, restores it. A second Escape
//! clears the cursors as before.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (the layout, views, notices); [`Requests`], [`crate::state::Intent`]; [`crate::ui::views`]; [`crate::ui::regions::workspace::notices`]; [`crate::theme`] |
//! | Used by | [`crate::ui::regions::workspace`] (the central area, once a recording is open) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod divider;
pub(crate) mod drag;
pub(crate) mod tabs;

use crate::requests::Requests;
use crate::state::layout::Node;
use crate::state::{AppState, SplitAxis, ViewId};
use crate::theme;
use crate::ui::regions::workspace::notices;
use crate::ui::{shortcuts, views};
use eframe::egui;

/// Height of a panel's tab bar.
pub(crate) const TAB_BAR_HEIGHT: f32 = 34.0;
/// Width of the band a divider can be grabbed in (its line is 1 pt).
pub(crate) const DIVIDER_BAND: f32 = theme::SHEET_GAP;
/// Widest a notice gets over the dock.
const NOTICE_WIDTH: f32 = 440.0;
/// Gap between the dock's top and the notices over it.
const NOTICE_GAP: f32 = 8.0;

/// One tab group's panel.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Panel {
    /// Where it is, tab bar included.
    pub(crate) rect: egui::Rect,
    /// Its views, in tab order.
    pub(crate) views: Vec<ViewId>,
    /// The view shown.
    pub(crate) active: ViewId,
}

/// A divider between two children of a split.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Divider {
    /// The split's place in the tree (child indices from the root).
    pub(crate) path: Vec<usize>,
    /// The divider sits between the children `index` and `index + 1`.
    pub(crate) index: usize,
    /// Its hit band.
    pub(crate) rect: egui::Rect,
    /// How the split lays out its children.
    pub(crate) axis: SplitAxis,
    /// The length along the axis the children share: the split's, less its
    /// dividers.
    pub(crate) room: f32,
    /// The split's current shares.
    pub(crate) fractions: Vec<f32>,
}

/// The panels and dividers of a tree in an area.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Arranged {
    /// One per tab group.
    pub(crate) panels: Vec<Panel>,
    /// One between each pair of siblings.
    pub(crate) dividers: Vec<Divider>,
}

/// Returns the panels and dividers of `node` laid out in `area`.
pub(crate) fn arrange(node: &Node, area: egui::Rect) -> Arranged {
    let mut arranged = Arranged::default();
    arrange_into(node, area, &mut Vec::new(), &mut arranged);
    arranged
}

/// Adds the panels and dividers of `node` in `area`; `path` is `node`'s.
fn arrange_into(node: &Node, area: egui::Rect, path: &mut Vec<usize>, out: &mut Arranged) {
    match node {
        Node::Tabs { views, active } => out.panels.push(Panel {
            rect: area,
            views: views.clone(),
            active: *active,
        }),
        Node::Split {
            axis,
            children,
            fractions,
        } => {
            let (rects, bands, room) = split_rects(area, *axis, fractions);
            for (index, (child, rect)) in children.iter().zip(&rects).enumerate() {
                path.push(index);
                arrange_into(child, *rect, path, out);
                path.pop();
            }
            for (index, rect) in bands.into_iter().enumerate() {
                out.dividers.push(Divider {
                    path: path.clone(),
                    index,
                    rect,
                    axis: *axis,
                    room,
                    fractions: fractions.clone(),
                });
            }
        }
    }
}

/// Splits `area` along `axis` by `fractions`: the children's rectangles, the
/// divider bands between them, and the length the children share. The
/// dividers take [`DIVIDER_BAND`] each out of the length, so the children
/// plus the dividers fill the area exactly.
pub(crate) fn split_rects(
    area: egui::Rect,
    axis: SplitAxis,
    fractions: &[f32],
) -> (Vec<egui::Rect>, Vec<egui::Rect>, f32) {
    let count = fractions.len();
    let total = match axis {
        SplitAxis::Row => area.width(),
        SplitAxis::Column => area.height(),
    };
    let bands_length = DIVIDER_BAND * count.saturating_sub(1) as f32;
    let room = (total - bands_length).max(0.0);
    let along = |start: f32, length: f32| match axis {
        SplitAxis::Row => egui::Rect::from_min_size(
            egui::pos2(start, area.top()),
            egui::vec2(length, area.height()),
        ),
        SplitAxis::Column => egui::Rect::from_min_size(
            egui::pos2(area.left(), start),
            egui::vec2(area.width(), length),
        ),
    };
    let origin = match axis {
        SplitAxis::Row => area.left(),
        SplitAxis::Column => area.top(),
    };
    let mut at = origin;
    let mut children = Vec::with_capacity(count);
    let mut bands = Vec::new();
    for (index, fraction) in fractions.iter().enumerate() {
        let length = room * fraction;
        children.push(along(at, length));
        at += length;
        if index + 1 < count {
            bands.push(along(at, DIVIDER_BAND));
            at += DIVIDER_BAND;
        }
    }
    (children, bands, room)
}

/// The egui memory slot of the maximized panel: a view it holds.
fn maximized_id() -> egui::Id {
    egui::Id::new("dock_maximized")
}

/// Returns the view whose panel is maximized, if its panel is on the page
/// shown.
fn maximized(ctx: &egui::Context, state: &AppState) -> Option<ViewId> {
    ctx.data(|data| data.get_temp::<ViewId>(maximized_id()))
        .filter(|view| state.layout().page().contains(*view))
}

/// Sets which panel is maximized (the one holding `view`), or none.
fn set_maximized(ctx: &egui::Context, view: Option<ViewId>) {
    ctx.data_mut(|data| {
        if let Some(view) = view {
            data.insert_temp(maximized_id(), view);
        } else {
            data.remove::<ViewId>(maximized_id());
        }
    });
}

/// Draws the layout in `area`, and the notices over its top-right corner.
pub(crate) fn show(ui: &mut egui::Ui, area: egui::Rect, state: &AppState, requests: &mut Requests) {
    views::plot::panel::clear_hover(ui.ctx());
    // Escape cancels a tab drag, else restores a maximized panel. The plots draw
    // below: they must not clear their cursors with the same press.
    if drag::dragged(ui.ctx()).is_some() && shortcuts::escape(ui.ctx()) {
        drag::end(ui.ctx());
    }
    let mut maximized_view = maximized(ui.ctx(), state);
    if maximized_view.is_some() && shortcuts::escape(ui.ctx()) {
        set_maximized(ui.ctx(), None);
        maximized_view = None;
    }

    let arranged = arrange(state.layout().page(), area);
    let panels: Vec<Panel> = match maximized_view {
        Some(view) => arranged
            .panels
            .iter()
            .find(|panel| panel.views.contains(&view))
            .map(|panel| Panel {
                rect: area,
                ..panel.clone()
            })
            .into_iter()
            .collect(),
        None => arranged.panels,
    };
    let is_maximized = maximized_view.is_some();
    for panel in &panels {
        draw_panel(ui, panel, state, requests, is_maximized);
        // Over the view's own background, which reaches the sheet's edge.
        let palette = theme::active_palette(ui.ctx());
        ui.painter().rect_stroke(
            panel.rect.shrink(1.0),
            theme::SHEET_RADIUS,
            egui::Stroke::new(1.0_f32, palette.separator),
            egui::StrokeKind::Outside,
        );
    }
    if !is_maximized {
        for divider in &arranged.dividers {
            divider::show(ui, divider, requests);
        }
        drag::show(ui, &panels, state, requests);
    }

    if !state.notices().is_empty() {
        let width = NOTICE_WIDTH.min(area.width());
        let corner = egui::pos2(
            area.right() - width,
            area.top() + TAB_BAR_HEIGHT + NOTICE_GAP,
        );
        let region = egui::Rect::from_min_size(corner, egui::vec2(width, area.height()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(region), |ui| {
            notices::show(ui, state.notices(), requests);
        });
    }
}

/// Draws one panel as a sheet: its tab bar and its active view.
fn draw_panel(
    ui: &mut egui::Ui,
    panel: &Panel,
    state: &AppState,
    requests: &mut Requests,
    is_maximized: bool,
) {
    let palette = theme::active_palette(ui.ctx());
    let bar_height = TAB_BAR_HEIGHT.min(panel.rect.height());
    let bar = egui::Rect::from_min_size(panel.rect.min, egui::vec2(panel.rect.width(), bar_height));
    let content =
        egui::Rect::from_min_max(egui::pos2(panel.rect.left(), bar.bottom()), panel.rect.max);
    let sheet = crate::ui::regions::sheet_frame(palette);
    ui.painter().add(sheet.paint(panel.rect.shrink(1.0)));
    if tabs::show(ui, bar, panel, state, requests, is_maximized) {
        set_maximized(ui.ctx(), (!is_maximized).then_some(panel.active));
    }
    let Some(view) = state.views().get(panel.active) else {
        return;
    };
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("panel", view.id))
            .max_rect(content),
        |ui| {
            ui.set_clip_rect(content.intersect(ui.clip_rect()));
            crate::picture::capture(ui, content, view.id, |ui| {
                views::show(ui, content, view, state, requests);
            });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::layout::Layout;
    use crate::state::views::{PlotView, ViewKind, Views};

    fn area(width: f32, height: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(width, height))
    }

    #[test]
    fn a_row_split_honours_its_fractions_and_fills_the_area() {
        let a = area(1000.0, 400.0);
        let (children, bands, room) = split_rects(a, SplitAxis::Row, &[0.25, 0.75]);
        assert!((room - (1000.0 - DIVIDER_BAND)).abs() < 1e-3);
        assert!((children[0].width() - room * 0.25).abs() < 1e-3);
        assert!((children[1].width() - room * 0.75).abs() < 1e-3);
        assert!((children[0].left() - a.left()).abs() < 1e-3);
        assert!((children[1].right() - a.right()).abs() < 1e-3);
        assert_eq!(bands.len(), 1);
        assert!((bands[0].left() - children[0].right()).abs() < 1e-3);
        assert!((bands[0].right() - children[1].left()).abs() < 1e-3);
        assert!(children.iter().all(|c| (c.height() - 400.0).abs() < 1e-3));
    }

    #[test]
    fn a_column_split_stacks_with_dividers_between_and_nothing_overlaps() {
        let a = area(800.0, 600.0);
        let (children, bands, _) = split_rects(a, SplitAxis::Column, &[0.2, 0.3, 0.5]);
        assert_eq!(bands.len(), 2);
        let mut parts: Vec<egui::Rect> = Vec::new();
        for (index, child) in children.iter().enumerate() {
            parts.push(*child);
            if let Some(band) = bands.get(index) {
                parts.push(*band);
            }
        }
        for pair in parts.windows(2) {
            assert!(
                (pair[0].bottom() - pair[1].top()).abs() < 1e-3,
                "touching, no overlap"
            );
        }
        assert!((parts[0].top() - a.top()).abs() < 1e-3);
        assert!((parts[parts.len() - 1].bottom() - a.bottom()).abs() < 1e-3);
        assert!(parts.iter().all(|p| a.contains_rect(*p)));
    }

    #[test]
    fn the_smallest_window_still_fits_every_panel_inside_the_area() {
        let a = area(300.0, 160.0);
        let mut views = Views::default();
        for _ in 0..3 {
            views.add(ViewKind::Plot(PlotView::default())).unwrap();
        }
        let mut layout = Layout::arranged(&views);
        layout.add_split(ViewId(5), ViewId(1), SplitAxis::Row);
        let arranged = arrange(layout.page(), a);
        assert!(arranged.panels.len() >= 4);
        for panel in &arranged.panels {
            assert!(a.contains_rect(panel.rect), "{:?}", panel.rect);
            assert!(panel.rect.width() >= 0.0 && panel.rect.height() >= 0.0);
        }
        for divider in &arranged.dividers {
            assert!(a.contains_rect(divider.rect), "{:?}", divider.rect);
        }
    }

    #[test]
    fn the_default_stack_is_one_panel_per_view_in_order() {
        let mut views = Views::default();
        views.add(ViewKind::Plot(PlotView::default())).unwrap();
        let layout = Layout::arranged(&views);
        let arranged = arrange(layout.page(), area(600.0, 500.0));
        assert_eq!(arranged.panels.len(), 2);
        assert!(arranged.panels[0].rect.bottom() <= arranged.panels[1].rect.top());
        assert_eq!(arranged.dividers.len(), 1);
        assert!(arranged.dividers[0].path.is_empty());
    }
}
