//! # Dock Tab Bar
//!
//! A panel's tab bar, 28 pt high: one square, icon-less tab per view (the
//! shown one marked), a `+` that adds a tab, and at the right a maximize
//! toggle and a `⋯` menu (Split right, Split down, New readouts, the pages it
//! may go to, Remove). The active view's
//! own tab (the one Selection edits) gets a 2 pt accent bar at its left.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/dock/tabs.rs` | UI dock | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws a tab bar; pushes [`Intent::SetActiveView`], [`Intent::AddView`], [`Intent::RemoveView`]; a tab dragged starts a move ([`super::drag`]); returns whether maximize was toggled |
//! | [`strip`], [`Strip`], [`TAB_MIN`] | fn, struct, const | which tabs a bar shows and how wide: all at full width, else shrunk to equal shares, else as many as fit around the active one |
//! | [`ADD_TAB_LABEL`], [`MAXIMIZE_LABEL`], [`RESTORE_LABEL`], [`LINK_LABEL`], [`UNLINK_LABEL`], [`MENU_LABEL`], [`SPLIT_RIGHT_LABEL`], [`SPLIT_DOWN_LABEL`], [`REMOVE_LABEL`], [`NEW_READOUTS_LABEL`], [`NEW_TABLE_LABEL`], [`NEW_XY_LABEL`], [`NEW_SCENE_LABEL`], [`NEW_MAP_LABEL`], [`NEW_ALERTS_LABEL`], [`TO_PREVIOUS_PAGE_LABEL`], [`TO_NEXT_PAGE_LABEL`], [`TO_NEW_PAGE_LABEL`], [`OVERFLOW_LABEL`], [`OVERFLOW_ITEM_PREFIX`] | const | the controls' accessible names |
//!
//! Tabs never reach under the controls: when they do not fit they shrink,
//! their titles cut with … (whole on hover), and when even that is too wide
//! the bar shows those around the active tab and a chevron button lists
//! every tab. A tab's accessible name is the view's title. Double-clicking a tab
//! restores a maximized panel.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Panel`]; [`AppState`]; [`Requests`], [`Intent`], [`Place`], [`SplitAxis`]; [`crate::theme`] |
//! | Used by | [`super::show`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Panel;
use crate::requests::{FileCommand, Requests};
use crate::state::views::{
    AlertsView, MapView, PlotView, ReadoutsLook, ReadoutsView, TableView, ViewKind, XyView,
};
use crate::state::{AppState, Intent, Place, SplitAxis, ViewId};
use crate::theme;
use crate::ui::widgets::line;
use eframe::egui;

/// The `+` control's accessible name.
pub(crate) const ADD_TAB_LABEL: &str = "Add tab";
/// The maximize toggle's accessible name while the panel is not maximized.
pub(crate) const MAXIMIZE_LABEL: &str = "Maximize";
/// The maximize toggle's accessible name while it is.
pub(crate) const RESTORE_LABEL: &str = "Restore";
/// The link toggle's accessible name while the plot is linked (it unlinks).
pub(crate) const UNLINK_LABEL: &str = "Unlink time";
/// The link toggle's accessible name while the plot is unlinked (it links).
pub(crate) const LINK_LABEL: &str = "Link time";
/// The `⋯` control's accessible name.
pub(crate) const MENU_LABEL: &str = "Panel menu";
/// A menu item: an empty plot to the right of this panel.
pub(crate) const SPLIT_RIGHT_LABEL: &str = "Split right";
/// A menu item: an empty plot below this panel.
pub(crate) const SPLIT_DOWN_LABEL: &str = "Split down";
/// A menu item: remove the panel's shown view.
pub(crate) const REMOVE_LABEL: &str = "Remove";
/// The panel menu entry that adds a readouts view as a tab of the panel.
pub(crate) const NEW_READOUTS_LABEL: &str = "New readouts";
/// The `⋯` menu item that adds a bar chart of several channels.
pub(crate) const NEW_CHART_LABEL: &str = "New bar chart";
/// The `⋯` menu item that adds a table view.
pub(crate) const NEW_TABLE_LABEL: &str = "New table";
/// The `⋯` menu item that adds an XY view.
pub(crate) const NEW_XY_LABEL: &str = "New XY";
/// Text of the menu entry that asks for a scene file and shows it.
pub(crate) const NEW_SCENE_LABEL: &str = "New 3D view\u{2026}";
/// Text of the menu entry that adds a map.
pub(crate) const NEW_MAP_LABEL: &str = "New map";
/// The panel menu's item that adds a list of the alerts.
pub(crate) const NEW_ALERTS_LABEL: &str = "New alerts";
/// The panel menu's item that asks for a template and shows the data as it says.
pub(crate) const NEW_FROM_TEMPLATE_LABEL: &str = "New from a template\u{2026}";
/// A menu item: the shown view, without its data, goes to a file for other data.
pub(crate) const SAVE_TEMPLATE_LABEL: &str = "Save as a template\u{2026}";
/// A menu item: the shown view goes to the page before.
pub(crate) const TO_PREVIOUS_PAGE_LABEL: &str = "Move to the previous page";
/// A menu item: the shown view goes to the page after.
pub(crate) const TO_NEXT_PAGE_LABEL: &str = "Move to the next page";
/// A menu item: the shown view goes to a page of its own, after the last.
pub(crate) const TO_NEW_PAGE_LABEL: &str = "Move to a new page";
/// What the panel menu calls writing the plot to a picture file.
pub(crate) const EXPORT_PICTURE_LABEL: &str = "Export as a picture\u{2026}";
/// The accessible name of the button listing every tab, when some do not fit.
pub(crate) const OVERFLOW_LABEL: &str = "All tabs";
/// What starts the accessible name of a tab in that list.
pub(crate) const OVERFLOW_ITEM_PREFIX: &str = "Show tab: ";
/// Space around the filled part of a tab, inside its cell.
const TAB_INSET: egui::Vec2 = egui::vec2(3.0, 5.0);
/// Inset of a tab's title from its edges.
const TAB_PAD: f32 = 12.0;
/// Side of a bar control's hit area.
const CONTROL_SIDE: f32 = 24.0;
/// Narrowest a tab gets before tabs are left out of the bar.
pub(crate) const TAB_MIN: f32 = 96.0;
/// Room the controls at the right take: the link toggle, maximize and the
/// menu, and the gap after them.
const RIGHT_CONTROLS: f32 = 3.0 * CONTROL_SIDE + 8.0;

/// Which tabs a bar shows and how wide each is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Strip {
    /// The width of each shown tab, in order.
    pub(crate) widths: Vec<f32>,
    /// The first shown tab.
    pub(crate) first: usize,
    /// How many tabs there are, shown or not.
    pub(crate) count: usize,
}

impl Strip {
    /// Returns the shown tabs' indices.
    pub(crate) fn shown(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.widths.len()
    }

    /// Returns whether some tabs are not shown.
    pub(crate) fn overflows(&self) -> bool {
        self.widths.len() < self.count
    }
}

/// Lays the tabs out in `room`: each at its `natural` width when they all
/// fit; else each shrinks to an equal share (its title cut with `…`), never
/// under [`TAB_MIN`]; and when even that is too wide, as many as fit are
/// shown around the `active` one, which is always among them.
pub(crate) fn strip(natural: &[f32], active: usize, room: f32) -> Strip {
    let count = natural.len();
    if natural.iter().sum::<f32>() <= room {
        return Strip {
            widths: natural.to_vec(),
            first: 0,
            count,
        };
    }
    let share = room / count.max(1) as f32;
    if share >= TAB_MIN {
        return Strip {
            widths: natural.iter().map(|width| width.min(share)).collect(),
            first: 0,
            count,
        };
    }
    let width = |index: usize| natural[index].min(TAB_MIN);
    let active = active.min(count.saturating_sub(1));
    let (mut first, mut end) = (active, (active + 1).min(count));
    let mut used = if count > 0 { width(active) } else { 0.0 };
    // Grow around the active tab, to the right first, while tabs fit.
    loop {
        let mut grown = false;
        if end < count && used + width(end) <= room {
            used += width(end);
            end += 1;
            grown = true;
        }
        if first > 0 && used + width(first - 1) <= room {
            first -= 1;
            used += width(first);
            grown = true;
        }
        if !grown {
            break;
        }
    }
    Strip {
        widths: (first..end).map(width).collect(),
        first,
        count,
    }
}

/// Draws `panel`'s tab bar in `bar`: the tabs, laid out to fit beside the
/// controls (see [`strip`]); when some do not fit, a button listing every
/// tab; `+`; and at the right the link toggle, maximize and the menu.
/// Returns whether the maximize toggle was used (or a tab double-clicked
/// while maximized).
pub(crate) fn show(
    ui: &mut egui::Ui,
    bar: egui::Rect,
    panel: &Panel,
    state: &AppState,
    requests: &mut Requests,
    is_maximized: bool,
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter_at(bar);
    // The panel's controls are told apart by the first view in its group.
    let key = panel.views.first().copied().unwrap_or(panel.active);
    let mut toggled = right_controls(ui, bar, panel, state, requests, (key, is_maximized));

    let titles: Vec<(ViewId, String)> = panel
        .views
        .iter()
        .filter_map(|view| {
            state
                .views()
                .get(*view)
                .map(|shown| (*view, crate::ui::views::plot::tab_title(shown, state)))
        })
        .collect();
    let font = egui::FontId::new(theme::TEXT_BODY, theme::medium());
    let natural: Vec<f32> = titles
        .iter()
        .map(|(_, title)| {
            painter
                .layout_no_wrap(title.clone(), font.clone(), palette.text_primary)
                .size()
                .x
                + 2.0 * TAB_PAD
        })
        .collect();
    let active = titles
        .iter()
        .position(|(view, _)| *view == panel.active)
        .unwrap_or(0);
    let start = bar.left();
    // The tabs end before `+`, the overflow button and the right controls.
    let right_end = bar.right() - RIGHT_CONTROLS;
    let mut layout = strip(
        &natural,
        active,
        (right_end - start - CONTROL_SIDE).max(0.0),
    );
    if layout.overflows() {
        layout = strip(
            &natural,
            active,
            (right_end - start - 2.0 * CONTROL_SIDE).max(0.0),
        );
    }
    let mut x = start;
    for (index, width) in layout.shown().zip(&layout.widths) {
        let (view, title) = &titles[index];
        let double_clicked = tab(
            ui,
            (bar, x, *width),
            (*view, title, panel),
            state,
            requests,
            is_maximized,
        );
        toggled |= double_clicked && is_maximized;
        x += width;
    }
    if layout.overflows() {
        let more = control(ui, bar, x, OVERFLOW_LABEL, key);
        paint_chevron(&painter, more.rect, palette.text_secondary);
        overflow_menu(&more, &titles, panel, state, requests);
        x = more.rect.right();
    }

    // `+`: another plot as a tab of this group.
    let add = control(ui, bar, x, ADD_TAB_LABEL, key);
    paint_plus(&painter, add.rect, palette.text_muted);
    if add.clicked() {
        requests.intents.push(Intent::AddView {
            kind: ViewKind::Plot(PlotView::overlay()),
            place: Place::Tab(panel.active),
        });
    }
    toggled
}

/// Draws the controls at the bar's right: the menu, maximize and the link
/// toggle. Returns whether maximize was used.
fn right_controls(
    ui: &mut egui::Ui,
    bar: egui::Rect,
    panel: &Panel,
    state: &AppState,
    requests: &mut Requests,
    (key, is_maximized): (ViewId, bool),
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter_at(bar);
    let menu = control(ui, bar, bar.right() - CONTROL_SIDE - 4.0, MENU_LABEL, key);
    paint_dots(&painter, menu.rect, palette.text_muted);
    menu_items(&menu, panel, state, requests);
    let maximize_name = if is_maximized {
        RESTORE_LABEL
    } else {
        MAXIMIZE_LABEL
    };
    let maximize = control(ui, bar, menu.rect.left() - CONTROL_SIDE, maximize_name, key);
    paint_square(&painter, maximize.rect, palette.text_muted);
    // The link toggle, before maximize: follow the shared time range, or keep
    // the plot's own.
    let linked = state
        .views()
        .get(panel.active)
        .and_then(|view| view.kind.plot_time())
        .map(|time| time.is_linked());
    if let Some(linked) = linked {
        let name = if linked { UNLINK_LABEL } else { LINK_LABEL };
        let toggle = control(ui, bar, maximize.rect.left() - CONTROL_SIDE, name, key);
        paint_link(&painter, toggle.rect, palette.text_muted, !linked);
        if toggle.clicked() {
            requests.intents.push(Intent::SetPlotTime {
                view: panel.active,
                linked: !linked,
            });
        }
    }
    maximize.clicked()
}

/// The overflow button's menu: every tab of the panel, the shown one marked;
/// choosing one shows it (and brings it into the bar).
fn overflow_menu(
    button: &egui::Response,
    titles: &[(ViewId, String)],
    panel: &Panel,
    state: &AppState,
    requests: &mut Requests,
) {
    egui::Popup::menu(button).show(|ui| {
        for (view, title) in titles {
            let shown = *view == panel.active;
            let item = ui.selectable_label(shown, title);
            let name = format!("{OVERFLOW_ITEM_PREFIX}{title}");
            item.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, shown, &name)
            });
            if item.clicked() {
                if !shown || state.views().active().id != *view {
                    requests.intents.push(Intent::SetActiveView(*view));
                }
                ui.close();
            }
        }
    });
}

/// Draws the tab of `view` titled `title` in `bar` from `x`, `width` wide
/// (the title cut with `…` to fit): clicking shows it, dragging moves the
/// view (not while the panel is maximized: there is nowhere to drop it).
/// Returns whether it was double-clicked.
fn tab(
    ui: &mut egui::Ui,
    (bar, x, width): (egui::Rect, f32, f32),
    (view, title, panel): (ViewId, &str, &Panel),
    state: &AppState,
    requests: &mut Requests,
    is_maximized: bool,
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let rect = egui::Rect::from_min_size(egui::pos2(x, bar.top()), egui::vec2(width, bar.height()));
    let painter = ui.painter_at(rect.intersect(bar));
    let shown = view == panel.active;
    let sense = if is_maximized {
        egui::Sense::click()
    } else {
        egui::Sense::click_and_drag()
    };
    let response = ui.interact(rect, ui.id().with(("tab", view)), sense);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, shown, title));
    if response.drag_started() {
        super::drag::begin(ui.ctx(), view);
    }
    if response.hovered() && !is_maximized {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let pill = rect.shrink2(egui::vec2(TAB_INSET.x, TAB_INSET.y));
    // The active view (the one Selection edits) has the stronger tab.
    if view == state.views().active().id {
        painter.rect_filled(pill, theme::CONTROL_RADIUS, palette.selection_background);
    } else if shown {
        painter.rect_filled(pill, theme::CONTROL_RADIUS, palette.panel_background_alt);
    } else if response.hovered() {
        painter.rect_filled(pill, theme::CONTROL_RADIUS, palette.surface_overlay);
    }
    let font = egui::FontId::new(theme::TEXT_BODY, theme::medium());
    let color = if shown {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    let galley = line::elided(&painter, title, &font, color, width - 2.0 * TAB_PAD);
    let cut = line::is_cut(&galley, title);
    painter.galley(
        egui::pos2(
            rect.left() + TAB_PAD,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        palette.text_primary,
    );
    let response = if cut {
        // A cut title shows whole on hover.
        response.on_hover_text(title)
    } else {
        response
    };
    if response.clicked() && (!shown || state.views().active().id != view) {
        requests.intents.push(Intent::SetActiveView(view));
    }
    response.double_clicked()
}

/// Returns a square control in `bar` at `x`, named `name`.
fn control(
    ui: &mut egui::Ui,
    bar: egui::Rect,
    x: f32,
    name: &str,
    panel: ViewId,
) -> egui::Response {
    let rect = egui::Rect::from_center_size(
        egui::pos2(x + CONTROL_SIDE / 2.0, bar.center().y),
        egui::Vec2::splat(CONTROL_SIDE),
    );
    let response = ui.interact(
        rect,
        ui.id().with(("control", name, panel)),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if response.hovered() {
        ui.painter_at(bar).rect_filled(
            rect,
            theme::SMALL_RADIUS,
            theme::active_palette(ui.ctx()).surface_overlay,
        );
    }
    response
}

/// The `⋯` menu's items that move `view` to another page: to the one before
/// and the one after, where there is one, and to a new one unless the view is
/// alone on its page.
fn page_items(ui: &mut egui::Ui, view: ViewId, state: &AppState, requests: &mut Requests) {
    let layout = state.layout();
    let (shown, pages) = (layout.shown(), layout.pages());
    let alone = layout.page().order() == [view];
    let next = shown + 1;
    let items = [
        (TO_PREVIOUS_PAGE_LABEL, shown.checked_sub(1)),
        (TO_NEXT_PAGE_LABEL, (next < pages).then_some(next)),
        (TO_NEW_PAGE_LABEL, (!alone).then_some(pages)),
    ];
    for (label, page) in items {
        if let Some(page) = page {
            if ui.button(label).clicked() {
                requests.intents.push(Intent::MoveToPage { view, page });
            }
        }
    }
}

/// The `⋯` menu's items about templates: a new view from one and, for a `view`
/// that shows channels, one from the view.
fn template_items(ui: &mut egui::Ui, view: ViewId, state: &AppState, requests: &mut Requests) {
    if ui.button(NEW_FROM_TEMPLATE_LABEL).clicked() {
        requests.run(FileCommand::ChooseTemplate(view));
    }
    let shown = state.views().get(view);
    let channels = shown.and_then(|view| view.kind.channels());
    if channels.is_some_and(|channels| !channels.is_empty())
        && ui.button(SAVE_TEMPLATE_LABEL).clicked()
    {
        requests.run(FileCommand::SaveTemplate(view));
    }
}

/// The `⋯` menu: split, move and remove, for the panel's shown view.
fn menu_items(menu: &egui::Response, panel: &Panel, state: &AppState, requests: &mut Requests) {
    let last = state.views().iter().count() < 2;
    egui::Popup::menu(menu).show(|ui| {
        let plot = || ViewKind::Plot(PlotView::overlay());
        if ui.button(SPLIT_RIGHT_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: plot(),
                place: Place::Split(panel.active, SplitAxis::Row),
            });
        }
        if ui.button(SPLIT_DOWN_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: plot(),
                place: Place::Split(panel.active, SplitAxis::Column),
            });
        }
        if ui.button(NEW_READOUTS_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: ViewKind::Readouts(ReadoutsView::default()),
                place: Place::Tab(panel.active),
            });
        }
        if ui.button(NEW_CHART_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: ViewKind::Readouts(ReadoutsView {
                    look: ReadoutsLook::Chart,
                    ..ReadoutsView::default()
                }),
                place: Place::Tab(panel.active),
            });
        }
        if ui.button(NEW_TABLE_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: ViewKind::Table(TableView::default()),
                place: Place::Tab(panel.active),
            });
        }
        if ui.button(NEW_XY_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: ViewKind::Xy(XyView::default()),
                place: Place::Tab(panel.active),
            });
        }
        if ui.button(NEW_SCENE_LABEL).clicked() {
            requests.run(FileCommand::ChooseScene(panel.active));
        }
        if ui.button(NEW_MAP_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: ViewKind::Map(MapView::default()),
                place: Place::Tab(panel.active),
            });
        }
        if ui.button(NEW_ALERTS_LABEL).clicked() {
            requests.intents.push(Intent::AddView {
                kind: ViewKind::Alerts(AlertsView::default()),
                place: Place::Tab(panel.active),
            });
        }
        let shown = state.views().get(panel.active).map(|view| &view.kind);
        if matches!(shown, Some(ViewKind::Plot(_))) && ui.button(EXPORT_PICTURE_LABEL).clicked() {
            requests.run(FileCommand::ExportPicture(panel.active));
        }
        template_items(ui, panel.active, state, requests);
        page_items(ui, panel.active, state, requests);
        if ui
            .add_enabled(!last, egui::Button::new(REMOVE_LABEL))
            .clicked()
        {
            requests.intents.push(Intent::RemoveView(panel.active));
        }
    });
}

/// Paints a downward chevron in `rect`: the list of every tab.
fn paint_chevron(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.25_f32, color);
    let c = rect.center();
    painter.line_segment(
        [egui::pos2(c.x - 4.0, c.y - 2.0), egui::pos2(c.x, c.y + 2.0)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(c.x, c.y + 2.0), egui::pos2(c.x + 4.0, c.y - 2.0)],
        stroke,
    );
}

/// Paints a plus in `rect`.
fn paint_plus(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.0_f32, color);
    let c = rect.center();
    painter.hline(c.x - 4.0..=c.x + 4.0, c.y, stroke);
    painter.vline(c.x, c.y - 4.0..=c.y + 4.0, stroke);
}

/// Paints three dots in `rect`.
fn paint_dots(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let c = rect.center();
    for dx in [-5.0_f32, 0.0, 5.0] {
        painter.circle_filled(egui::pos2(c.x + dx, c.y), 1.2, color);
    }
}

/// Paints a small square outline in `rect`: the maximize symbol.
fn paint_square(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    painter.rect_stroke(
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(9.0)),
        0.0,
        egui::Stroke::new(1.0_f32, color),
        egui::StrokeKind::Inside,
    );
}

/// Paints a link in `rect`: two joined rings, struck through when `broken`.
fn paint_link(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32, broken: bool) {
    let c = rect.center();
    let stroke = egui::Stroke::new(1.0_f32, color);
    painter.circle_stroke(egui::pos2(c.x - 3.0, c.y), 3.5, stroke);
    painter.circle_stroke(egui::pos2(c.x + 3.0, c.y), 3.5, stroke);
    if broken {
        painter.line_segment(
            [
                egui::pos2(c.x - 6.0, c.y + 6.0),
                egui::pos2(c.x + 6.0, c.y - 6.0),
            ],
            stroke,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_that_fit_keep_their_width_and_the_rest_shrink_to_a_share() {
        let all = strip(&[100.0, 120.0, 80.0], 1, 400.0);
        assert_eq!(all.widths, vec![100.0, 120.0, 80.0]);
        assert!(!all.overflows());
        let shrunk = strip(&[200.0, 200.0, 80.0], 0, 360.0);
        assert_eq!(shrunk.widths, vec![120.0, 120.0, 80.0], "a share of 120");
        assert!(!shrunk.overflows());
        assert!(shrunk.widths.iter().sum::<f32>() <= 360.0);
    }

    #[test]
    fn too_many_tabs_show_those_around_the_active_one() {
        let natural = vec![200.0; 10];
        for active in [0, 4, 9] {
            let layout = strip(&natural, active, 300.0);
            assert!(layout.overflows());
            assert!(layout.shown().contains(&active), "{active}: {layout:?}");
            assert!(layout
                .widths
                .iter()
                .all(|width| (*width - TAB_MIN).abs() < 1e-3));
            assert!(layout.widths.iter().sum::<f32>() <= 300.0);
            assert_eq!(layout.widths.len(), 3, "as many as fit");
        }
        // No room at all: the active tab still shows.
        let tight = strip(&natural, 5, 10.0);
        assert_eq!(tight.shown(), 5..6);
    }
}
