//! # Pages
//!
//! The controls of the pages of views, in the top bar: the page before, which
//! page is shown of how many, the page after, and a new page. The same is
//! reached with Ctrl Page Up and Ctrl Page Down, and with the Find box; a view
//! goes to another page with its panel's menu ([`crate::ui::dock`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/pages.rs` | UI regions | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows the controls in the top bar, from right to left; pushes [`Intent::TurnPage`] and [`Intent::AddView`] |
//! | [`keys`] | fn | what the keys of the pages ask for |
//! | [`turn`], [`new_page`] | fn | the intent that shows the page before or after, if there is one; the one that adds a page with an empty plot |
//! | [`PREVIOUS_LABEL`], [`NEXT_LABEL`], [`NEW_LABEL`] | const | the controls' accessible names |
//!
//! Only the page shown is drawn: a view on another page costs no frame time.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (its [`Layout`](crate::state::Layout)); [`Intent`], [`Place`]; [`button::icon`], [`Icon`]; [`crate::theme`] |
//! | Used by | [`super::top_bar`], [`super::find`], [`crate::app::OctantApp`] (the keys) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::views::{PlotView, ViewKind};
use crate::state::{AppState, Intent, Place};
use crate::theme;
use crate::ui::shortcuts;
use crate::ui::widgets::button;
use crate::ui::widgets::icon::Icon;
use eframe::egui;

/// The button that shows the page before.
pub(crate) const PREVIOUS_LABEL: &str = "Previous page";
/// The button that shows the page after.
pub(crate) const NEXT_LABEL: &str = "Next page";
/// The button that adds a page.
pub(crate) const NEW_LABEL: &str = "New page";
/// The clickable width and height of each button.
const HIT_SIZE: f32 = 24.0;

/// Which way to turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// To the page before.
    Back,
    /// To the page after.
    On,
}

/// Returns the intent that shows the page before or after the one shown;
/// `None` when there is none.
pub(crate) fn turn(state: &AppState, turn: Turn) -> Option<Intent> {
    let layout = state.layout();
    let page = match turn {
        Turn::Back => layout.shown().checked_sub(1),
        Turn::On => Some(layout.shown() + 1).filter(|page| *page < layout.pages()),
    };
    page.map(Intent::TurnPage)
}

/// Returns the intent that adds a page, with an empty plot, after the one
/// shown.
pub(crate) fn new_page() -> Intent {
    Intent::AddView {
        kind: ViewKind::Plot(PlotView::overlay()),
        place: Place::Page,
    }
}

/// Returns what the keys ask for: Ctrl Page Up shows the page before, Ctrl
/// Page Down the one after. They are taken before a view reads the plain keys.
pub(crate) fn keys(context: &egui::Context, state: &AppState) -> Option<Intent> {
    let pressed = |keys| context.input_mut(|input| input.consume_shortcut(keys));
    let (back, on) = (
        pressed(&shortcuts::PAGE_BEFORE),
        pressed(&shortcuts::PAGE_AFTER),
    );
    let back = back.then(|| turn(state, Turn::Back)).flatten();
    back.or_else(|| on.then(|| turn(state, Turn::On)).flatten())
}

/// Shows the controls, in a layout that goes from right to left.
pub(crate) fn render(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let layout = state.layout();
    let (shown, pages) = (layout.shown() + 1, layout.pages());
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if control(ui, Icon::Add, NEW_LABEL, "New page", true) {
            requests.intents.push(new_page());
        }
        let next = turn(state, Turn::On);
        let hint = |name, keys| format!("{name} ({})", shortcuts::text(keys));
        if control(
            ui,
            Icon::Next,
            NEXT_LABEL,
            &hint("Next page", shortcuts::PAGE_AFTER),
            next.is_some(),
        ) {
            requests.intents.extend(next);
        }
        let count = theme::small(format!("{shown} / {pages}"), palette.text_secondary);
        ui.label(count)
            .on_hover_text(format!("Page {shown} of {pages}"));
        let back = turn(state, Turn::Back);
        let hint = hint("Previous page", shortcuts::PAGE_BEFORE);
        if control(ui, Icon::Previous, PREVIOUS_LABEL, &hint, back.is_some()) {
            requests.intents.extend(back);
        }
    });
}

/// Shows one button, dimmed while it has nothing to do. Returns whether it was
/// clicked.
fn control(ui: &mut egui::Ui, icon: Icon, name: &str, hint: &str, enabled: bool) -> bool {
    let palette = theme::active_palette(ui.ctx());
    ui.add_enabled_ui(enabled, |ui| {
        let tint = if enabled {
            palette.text_secondary
        } else {
            palette.text_muted
        };
        let response = button::icon(ui, icon, HIT_SIZE, theme::ICON_SIZE, tint);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name)
        });
        response.on_hover_text(hint).clicked()
    })
    .inner
}
