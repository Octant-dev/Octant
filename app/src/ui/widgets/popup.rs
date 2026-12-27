//! # Popup Forms
//!
//! A small form over a panel, for one thing the user pointed at: a menu asks
//! for it, and the panel that owns it draws it from then on, until it is
//! finished or Escape is pressed. What is typed is kept in the memory of egui,
//! not in the state: it is nobody else's.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/popup.rs` | UI | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Popup`] | struct | a popup by its name, with its width |
//! | [`Popup::ask`] | fn | asks for it to be opened for a target |
//! | [`Popup::form`] | fn | the form to draw this frame: one made for the target asked for, or the one open |
//! | [`Popup::close`] | fn | closes it |
//! | [`Popup::show`] | fn | draws the form, and keeps it or closes it as its fields say |
//! | [`title`] | fn | the first line of a form |
//!
//! ```text
//! menu:   POPUP.ask(context, target)
//! panel:  let form = POPUP.form(context, |target| …)?;
//!         POPUP.show(context, at, form, |ui, form| finished)
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::theme`]; `eframe::egui` |
//! | Used by | [`crate::ui::regions::align_form`], [`crate::ui::regions::run_details`], [`crate::ui::regions::source_explorer::transitions`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::theme;
use crate::ui::shortcuts;
use eframe::egui;

/// From the popup's edge to its contents, in points.
const MARGIN: i8 = 10;

/// A popup that holds a form.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Popup {
    /// Its name, which no other popup has.
    pub(crate) name: &'static str,
    /// Its width, in points.
    pub(crate) width: f32,
}

impl Popup {
    /// Returns where the form is kept while it is open.
    fn id(self) -> egui::Id {
        egui::Id::new(self.name)
    }

    /// Returns where the target asked for is left.
    fn asked(self) -> egui::Id {
        self.id().with("asked")
    }

    /// Asks for the popup to be opened for `target`: it is when its panel next
    /// draws it.
    pub(crate) fn ask<T>(self, context: &egui::Context, target: T)
    where
        T: Clone + Send + Sync + 'static,
    {
        context.data_mut(|data| data.insert_temp(self.asked(), target));
    }

    /// Returns the form to draw this frame: the one `open` makes for a target
    /// asked for, or else the one that is open. `None` while the popup is
    /// closed; Escape closes it.
    pub(crate) fn form<T, F>(
        self,
        context: &egui::Context,
        open: impl FnOnce(T) -> Option<F>,
    ) -> Option<F>
    where
        T: Clone + Send + Sync + 'static,
        F: Clone + Send + Sync + 'static,
    {
        let asked = context.data_mut(|data| {
            let asked = data.get_temp::<T>(self.asked());
            data.remove::<T>(self.asked());
            asked
        });
        let form = match asked.and_then(open) {
            Some(form) => form,
            None => context.data(|data| data.get_temp(self.id()))?,
        };
        if shortcuts::escape(context) {
            self.close::<F>(context);
            return None;
        }
        Some(form)
    }

    /// Closes the popup, forgetting its form.
    pub(crate) fn close<F: 'static>(self, context: &egui::Context) {
        context.data_mut(|data| data.remove::<F>(self.id()));
    }

    /// Draws `form` with its top left corner at `at`. `fields` draws what it
    /// holds and returns whether it is finished, which closes the popup.
    pub(crate) fn show<F>(
        self,
        context: &egui::Context,
        at: egui::Pos2,
        mut form: F,
        fields: impl FnOnce(&mut egui::Ui, &mut F) -> bool,
    ) where
        F: Clone + Send + Sync + 'static,
    {
        let palette = theme::active_palette(context);
        let border = egui::Stroke::new(1.0_f32, palette.border_strong);
        let frame = egui::Frame::new()
            .fill(palette.surface_overlay)
            .stroke(border)
            .corner_radius(theme::SHEET_RADIUS)
            .inner_margin(egui::Margin::same(MARGIN));
        let around = 2.0 * (f32::from(MARGIN) + border.width);
        let finished = egui::Area::new(self.id().with("area"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(context, |ui| {
                let inside = frame.show(ui, |ui| {
                    ui.set_width(self.width - around);
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    fields(ui, &mut form)
                });
                inside.inner
            })
            .inner;
        if finished {
            self.close::<F>(context);
        } else {
            context.data_mut(|data| data.insert_temp(self.id(), form));
        }
    }
}

/// Says what the form is for, on one line.
pub(crate) fn title(ui: &mut egui::Ui, text: String) {
    let palette = theme::active_palette(ui.ctx());
    let words = theme::body(text, palette.text_primary).family(theme::medium());
    ui.add(egui::Label::new(words).truncate());
}
