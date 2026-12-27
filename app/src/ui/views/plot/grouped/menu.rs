//! # Menu of a Plot in Lanes
//!
//! The right-click menu of a plot in lanes: that of every plot, with how its
//! rows are drawn and the value range of the number lane under the pointer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/menu.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | the menu |
//! | [`LaneMenu`] | struct | what a number lane tells it: where it is, its channels, its range and its fit |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::ui::views::plot::menu`] (what every plot has); [`crate::ui::views::plot::settings`] (the range fields) |
//! | Used by | [`super`]; [`super::number`] ([`LaneMenu`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::views::{RowStyle, ValueRange};
use crate::state::Intent;
use crate::ui::views::plot::menu::{plot_menu, Menu};
use crate::ui::views::plot::settings;
use eframe::egui;
use octant_origin::ChannelId;

/// What a number lane tells its menu: where it is, its channels, its manual
/// range and the automatic fit.
pub(super) struct LaneMenu {
    /// The lane's band.
    pub(super) rect: egui::Rect,
    /// The channels of the lane.
    pub(super) channels: Vec<ChannelId>,
    /// The manual range stored on its channels, if any.
    pub(super) range: Option<ValueRange>,
    /// The range the lane shows now.
    pub(super) fit: (f64, f64),
}

/// The plot's right-click menu: the overlay's, with the value range of the
/// number lane under the pointer (Automatic or Manual) among its items. The
/// range is stored on each channel of the lane.
pub(super) fn show(
    ui: &egui::Ui,
    response: &egui::Response,
    legend_rects: &[egui::Rect],
    menu: &Menu<'_>,
    lanes: &[LaneMenu],
    requests: &mut Requests,
) {
    let view = menu.view;
    // Which number lane the right-click is in, kept while the menu is open.
    let picked = response.id.with("lane_picked");
    let fields = settings::fields_id(response);
    plot_menu(
        ui,
        response,
        legend_rects,
        menu,
        requests,
        |ctx| {
            // The range fields start from the lane's range or its fit.
            let pos = ctx.input(|input| input.pointer.interact_pos());
            let index = pos.and_then(|pos| lanes.iter().position(|lane| lane.rect.contains(pos)));
            ctx.data_mut(|data| {
                data.insert_temp(picked, index);
                if let Some(lane) = index.and_then(|index| lanes.get(index)) {
                    data.insert_temp(fields, settings::prefill(lane.range, lane.fit));
                }
            });
        },
        |ui, requests| {
            for (rows, name) in [(RowStyle::Bars, "Bars"), (RowStyle::Steps, "Steps")] {
                let selected = menu.plot.rows == rows;
                let item = ui.selectable_label(selected, format!("Rows: {name}"));
                if item.clicked() && !selected {
                    requests.intents.push(Intent::SetRows { view, rows });
                    ui.close();
                }
            }
            let index = ui
                .data(|data| data.get_temp::<Option<usize>>(picked))
                .flatten();
            let Some(lane) = index.and_then(|index| lanes.get(index)) else {
                return;
            };
            ui.separator();
            settings::range_section(ui, lane.range, fields, |range| {
                for channel in &lane.channels {
                    requests.intents.push(Intent::SetValueRange {
                        view,
                        channel: channel.clone(),
                        range,
                    });
                }
            });
            ui.separator();
        },
    );
}
