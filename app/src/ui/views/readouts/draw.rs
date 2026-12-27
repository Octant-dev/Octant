//! # Readouts: Drawing
//!
//! Draws the cards of a view on the sheet they share: the hairlines between
//! them and, in each, its header, its value with the ring or the bar, and its
//! footer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/draw.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Table`] | struct | the cards of a view and how they are laid out: [`Table::draw`] |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Card`], [`Sheet`], [`Figures`], [`gauge`], [`header`]; [`Palette::at_level`](crate::theme::Palette::at_level) (amber at a warning, red at an alarm) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::card::Card;
use super::figure::{self, Figures, Placed};
use super::header::Menu;
#[cfg(test)]
use super::seen;
use super::sheet::{Foot, Sheet};
use super::{gauge, header};
use crate::requests::Requests;
use crate::state::ViewId;
use crate::theme;
use eframe::egui;
use octant_origin::ChannelId;

/// The cards of a view and how they are laid out.
pub(super) struct Table<'a> {
    /// The view.
    pub(super) view: ViewId,
    /// The channel of each card.
    pub(super) channels: &'a [ChannelId],
    /// The cards.
    pub(super) cards: &'a [Card],
    /// The layout they share.
    pub(super) sheet: Sheet,
    /// What the ids of the cards are made from.
    pub(super) id: egui::Id,
    /// The view's area, which nothing of a card paints beyond.
    pub(super) area: egui::Rect,
}

impl Table<'_> {
    /// Draws the cards from `origin` on.
    pub(super) fn draw(&self, ui: &mut egui::Ui, origin: egui::Pos2, requests: &mut Requests) {
        self.lines(ui, origin);
        let first = self.sheet.cell(origin, 0);
        let figures = self.sheet.parts(first);
        let figures = figures.map(|parts| Figures::new(ui, self.cards, &self.sheet, &parts));
        for (index, (card, channel)) in self.cards.iter().zip(self.channels).enumerate() {
            let cell = self.sheet.cell(origin, index);
            if cell.intersects(self.area) {
                let id = self.id.with(("readout_card", self.view, index));
                self.card(ui, (cell, id), (card, channel), figures.as_ref(), requests);
            }
        }
    }

    /// Paints the hairlines between the cards that begin at `origin`.
    fn lines(&self, ui: &egui::Ui, origin: egui::Pos2) {
        let palette = theme::active_palette(ui.ctx());
        let painter = ui.painter_at(self.area);
        let stroke = egui::Stroke::new(1.0_f32, palette.separator);
        for column in 1..self.sheet.columns {
            let x = self.sheet.cell(origin, column).left();
            painter.vline(x, self.area.y_range(), stroke);
        }
        for row in 1..self.sheet.rows {
            let y = self.sheet.cell(origin, row * self.sheet.columns).top();
            painter.hline(self.area.x_range(), y, stroke);
        }
    }

    /// Draws `card` in `cell`. A cell with no room inside its edge stays empty.
    fn card(
        &self,
        ui: &mut egui::Ui,
        (cell, id): (egui::Rect, egui::Id),
        (card, channel): (&Card, &ChannelId),
        figures: Option<&Figures>,
        requests: &mut Requests,
    ) {
        let palette = theme::active_palette(ui.ctx());
        let mut response = ui.interact(cell, id, egui::Sense::hover());
        let menu_id = id.with("menu");
        let menu_open = egui::Popup::is_id_open(ui.ctx(), menu_id);
        // Not `hovered`: a label over the card would take it.
        let hovered = response.contains_pointer();
        if hovered {
            ui.painter_at(self.area)
                .rect_filled(cell.shrink(1.0), 0.0, palette.surface_overlay);
        }
        let (Some(parts), Some(figures)) = (self.sheet.parts(cell), figures) else {
            return;
        };
        if self.sheet.foot != Foot::PathAndTime && !menu_open {
            // What the card has no line for.
            response = response.on_hover_text(format!("{}\n{}", card.detail, card.time));
        }
        drop(response);
        let scale = self.sheet.scale;
        ui.scope_builder(egui::UiBuilder::new().max_rect(parts.head), |ui| {
            scale_spacing(ui, scale);
            let menu = Menu {
                id: menu_id,
                shown: hovered || menu_open,
                target: (self.view, channel),
                card,
            };
            header::show(ui, menu, scale, requests);
        });
        let small = |text: &str| {
            egui::RichText::new(text)
                .size(theme::TEXT_CAPTION * scale)
                .color(palette.text_muted)
        };
        if let Some(line) = parts.path {
            write(ui, line, small(&card.detail));
        }
        if let Some(line) = parts.time {
            write(ui, line, small(&card.time).monospace());
        }
        let placed = figures.place(ui, card, &parts);
        #[cfg(test)]
        seen::placed(&card.label, (self.sheet, parts), placed);
        self.value(ui, card, &placed);
    }

    /// Paints the arc or bar of `card` and its value where they were `placed`.
    fn value(&self, ui: &mut egui::Ui, card: &Card, placed: &Placed) {
        let palette = theme::active_palette(ui.ctx());
        if let Some(gauge) = &card.gauge {
            let painter = ui.painter_at(self.area);
            let fill = palette.at_level(card.level, palette.text_secondary);
            if let Some(square) = placed.arc {
                gauge::draw_arc(&painter, square, gauge, fill, palette);
            }
            if let Some(track) = placed.bar {
                gauge::draw_bar(&painter, track, gauge, fill, palette);
            }
        }
        let color = if card.missing {
            palette.text_muted
        } else {
            palette.at_level(card.level, palette.text_primary)
        };
        #[cfg(test)]
        seen::painted(&card.label, color);
        let room = |rect: egui::Rect| rect.with_max_x(rect.right() + figure::SPARE);
        let value = egui::RichText::new(&card.value)
            .family(theme::typography::mono_medium())
            .size(placed.size)
            .color(color);
        write(ui, room(placed.headline), value);
        if let Some(unit) = placed.unit {
            let text = egui::RichText::new(&card.unit)
                .size(figure::unit_font(self.sheet.scale, placed.size))
                .color(palette.text_muted);
            write(ui, room(unit), text);
        }
    }
}

/// Writes `text` in `line`, from its left and in the middle of its height; what
/// has no room is cut with `…`.
fn write(ui: &mut egui::Ui, line: egui::Rect, text: egui::RichText) {
    let from_left = egui::Layout::left_to_right(egui::Align::Center);
    let builder = egui::UiBuilder::new().max_rect(line).layout(from_left);
    ui.new_child(builder)
        .add(egui::Label::new(text).truncate().selectable(false));
}

/// Scales the spacing of a card's `ui` by `scale`: the gaps between items,
/// and the minimum row height egui gives every horizontal row, so the header
/// row shrinks with the text in it.
fn scale_spacing(ui: &mut egui::Ui, scale: f32) {
    let spacing = ui.spacing_mut();
    spacing.item_spacing *= scale;
    spacing.interact_size.y *= scale;
}
