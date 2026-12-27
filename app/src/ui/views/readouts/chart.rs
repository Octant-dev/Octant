//! # Readouts: Bar Chart
//!
//! The channels of a readouts view as one chart: a bar for each, from zero to
//! its value. Channels of one unit share a scale, so that their bars can be
//! compared; each other unit has a scale of its own below.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/chart.rs` | UI views | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the chart in an area |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Card`] (what is said of a channel), [`super::header`] (the menu's entry); [`Ticks`]; [`AppState`] (colors, limits, units) |
//! | Used by | [`super::show`] |
//!
//! ## Design
//!
//! **The scale of a unit** has zero in it, the range of each of its channels by
//! the range rule of the cards, or else every value the channel has held, and
//! the values shown. It ends on round numbers: it holds still while a live value
//! moves, and grows by a whole step.
//!
//! **What has no bar.** A channel that is not a number, has no value or is not
//! loaded keeps its row with its text. Those with no unit to share stand last.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::card::Card;
use super::header::REMOVE_LABEL;
use crate::requests::Requests;
use crate::state::views::ReadoutsView;
use crate::state::{AppState, Intent, ViewId};
use crate::theme;
use crate::ui::widgets::axis::{label_under, Ticks};
use crate::ui::widgets::line;
use crate::ui::widgets::scroll;
use eframe::egui;
use octant_origin::{ChannelId, LimitLevel};

/// The least and the greatest height of a row.
const ROW: (f32, f32) = (24.0, 48.0);
/// The part of its row a bar is high.
const BAR: f32 = 0.5;
/// The height of the line with the numbers of a scale.
const AXIS: f32 = 26.0;
/// The space round the chart, and between its columns.
const PAD: f32 = 14.0;
/// The most of the width the names take.
const NAMES: f32 = 0.35;
/// The distance between two numbers of a scale, about.
const TICK_SPACING: f32 = 90.0;
/// A value as wide as most: the column of values is no narrower.
const WIDE_VALUE: &str = "-00,000.0";

/// The channels that share a scale.
#[derive(Debug)]
struct Group {
    /// Their unit.
    unit: Option<String>,
    /// Which of the view's channels they are.
    members: Vec<usize>,
    /// The scale, when there is a number to draw.
    scale: Option<Scale>,
}

/// The scale of a group.
#[derive(Debug)]
struct Scale {
    /// Its low and its high end.
    range: (f64, f64),
    /// Its round numbers.
    ticks: Ticks,
}

impl Scale {
    /// Returns the scale for values from `low` to `high`, with zero in it and
    /// round ends, that has about `target` steps.
    fn of((low, high): (f64, f64), target: usize) -> Self {
        let (low, mut high) = (low.min(0.0), high.max(0.0));
        if low >= high {
            high = 1.0;
        }
        let step = Ticks::of((low, high), target).step;
        let range = if step > 0.0 {
            ((low / step).floor() * step, (high / step).ceil() * step)
        } else {
            (low, high)
        };
        Self {
            range,
            ticks: Ticks::of(range, target),
        }
    }

    /// Returns where `value` is between `left` and `right`.
    fn x_of(&self, value: f64, room: egui::Rangef) -> f32 {
        let share = (value - self.range.0) / (self.range.1 - self.range.0);
        #[allow(clippy::cast_possible_truncation, reason = "a share of 1")]
        let share = share.clamp(0.0, 1.0) as f32;
        egui::lerp(room.min..=room.max, share)
    }
}

/// Returns the least and the greatest value the bar of the channel `id` may
/// need: its range, or what it has held, and the value of its `card`.
fn span_of(state: &AppState, id: &ChannelId, card: &Card) -> Option<(f64, f64)> {
    let value = card.number.filter(|value| value.is_finite())?;
    let known = state.limits_of(id).card_range(None);
    let known = known.or_else(|| state.channel(id).and_then(super::seen_by));
    let (low, high) = known
        .filter(|(low, high)| low.is_finite() && high.is_finite())
        .unwrap_or((value, value));
    Some((low.min(value), high.max(value)))
}

/// Groups the channels by unit, in the order of the first of each, for scales
/// of about `target` steps. Channels without a bar and a unit stand last.
fn groups(channels: &[ChannelId], cards: &[Card], state: &AppState, target: usize) -> Vec<Group> {
    let mut groups: Vec<(Group, Option<(f64, f64)>)> = Vec::new();
    let mut plain = Vec::new();
    for (index, (id, card)) in channels.iter().zip(cards).enumerate() {
        let unit = state.channel(id).and_then(|channel| channel.unit());
        if !card.numeric {
            plain.push(index);
            continue;
        }
        let span = span_of(state, id, card);
        let known = groups
            .iter_mut()
            .find(|(group, _)| group.unit.as_deref() == unit);
        if let Some((group, all)) = known {
            group.members.push(index);
            *all = match (*all, span) {
                (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                (a, b) => a.or(b),
            };
        } else {
            let group = Group {
                unit: unit.map(str::to_owned),
                members: vec![index],
                scale: None,
            };
            groups.push((group, span));
        }
    }
    let scaled = groups.into_iter().map(|(group, span)| Group {
        scale: span.map(|span| Scale::of(span, target)),
        ..group
    });
    let rest = (!plain.is_empty()).then_some(Group {
        unit: None,
        members: plain,
        scale: None,
    });
    scaled.chain(rest).collect()
}

/// The columns of the chart.
struct Columns {
    /// The names.
    names: egui::Rangef,
    /// The bars.
    bars: egui::Rangef,
    /// The right end of the values.
    right: f32,
}

impl Columns {
    /// Shares `width` out for channels called `names` with `cards`.
    fn new(
        painter: &egui::Painter,
        width: egui::Rangef,
        (names, cards): (&[String], &[Card]),
    ) -> Self {
        let widest =
            |least: f32, widths: &mut dyn Iterator<Item = f32>| widths.fold(least, f32::max);
        let name = |name: &String| line::text_width(painter, name, &name_font());
        let value = |card: &Card| line::text_width(painter, &card.value, &value_font());
        let least = line::text_width(painter, WIDE_VALUE, &value_font());
        let names = widest(0.0, &mut names.iter().map(name)).ceil();
        let values = widest(least, &mut cards.iter().map(value)).ceil();
        let left = width.min + PAD;
        let right = width.max - PAD;
        let names = names.min((right - left) * NAMES);
        let from = left + names + PAD;
        let values = values.min((right - from) / 2.0).max(0.0);
        Self {
            names: egui::Rangef::new(left, left + names),
            bars: egui::Rangef::new(from, (right - values - PAD).max(from)),
            right,
        }
    }
}

/// The font of a name.
fn name_font() -> egui::FontId {
    egui::FontId::proportional(theme::TEXT_BODY)
}

/// The font of a value.
fn value_font() -> egui::FontId {
    egui::FontId::monospace(theme::TEXT_BODY)
}

/// Draws the channels of `readouts`, whose `cards` say what they are, as a bar
/// chart in `area`; one too high for it scrolls.
pub(super) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    (view, readouts): (ViewId, &ReadoutsView),
    (cards, state): (&[Card], &AppState),
    requests: &mut Requests,
) {
    let among = state.names_among(&readouts.channels);
    let names = readouts.channels.iter();
    let names: Vec<String> = names.map(|id| state.name_of(id, &among)).collect();
    let columns = Columns::new(ui.painter(), area.x_range(), (&names, cards));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let target = (columns.bars.span() / TICK_SPACING).clamp(1.0, 20.0) as usize;
    let chart = Chart {
        view,
        channels: &readouts.channels,
        cards,
        groups: groups(&readouts.channels, cards, state, target),
        names,
        columns,
        area,
    };
    let axes = chart.groups.iter().filter(|group| group.scale.is_some());
    let axes = axes.count() as f32 * AXIS;
    let rows = cards.len() as f32;
    let row = ((area.height() - 2.0 * PAD - axes) / rows).clamp(ROW.0, ROW.1);
    let high = row * rows + axes + 2.0 * PAD;
    if high <= area.height() {
        chart.draw(ui, area.top() + PAD, row, state, requests);
        return;
    }
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let shown = egui::ScrollArea::vertical()
        .id_salt(("bar_chart", view))
        .auto_shrink(false)
        .show(&mut inside, |ui| {
            let (_, all) = ui.allocate_space(egui::vec2(area.width(), high));
            chart.draw(ui, all.top() + PAD, row, state, requests);
        });
    scroll::name(ui.ctx(), &shown, "the bars");
}

/// The chart of a view.
struct Chart<'a> {
    /// The view.
    view: ViewId,
    /// Its channels.
    channels: &'a [ChannelId],
    /// What is said of each.
    cards: &'a [Card],
    /// What each is called.
    names: Vec<String>,
    /// The channels by scale.
    groups: Vec<Group>,
    /// Where the columns are.
    columns: Columns,
    /// The view's area, which nothing is painted beyond.
    area: egui::Rect,
}

impl Chart<'_> {
    /// Draws the groups from `top` down, each row `row` high.
    fn draw(
        &self,
        ui: &mut egui::Ui,
        top: f32,
        row: f32,
        state: &AppState,
        requests: &mut Requests,
    ) {
        let mut y = top;
        for group in &self.groups {
            let end = y + row * group.members.len() as f32;
            if let Some(scale) = &group.scale {
                self.axis(ui, (y, end), (scale, group.unit.as_deref()));
            }
            for index in &group.members {
                let rect = egui::Rect::from_x_y_ranges(self.area.x_range(), y..=y + row);
                if rect.intersects(self.area) {
                    self.row(ui, rect, *index, (group.scale.as_ref(), state), requests);
                }
                y += row;
            }
            if group.scale.is_some() {
                y += AXIS;
            }
        }
    }

    /// Draws the lines of `scale` behind the rows from `top` to `end`, its
    /// numbers under them and `unit` after the numbers.
    fn axis(&self, ui: &egui::Ui, (top, end): (f32, f32), (scale, unit): (&Scale, Option<&str>)) {
        let palette = theme::active_palette(ui.ctx());
        let painter = ui.painter_at(self.area);
        let font = egui::FontId::monospace(theme::TEXT_CAPTION);
        for (value, label) in scale.ticks.labelled() {
            let x = scale.x_of(value, self.columns.bars);
            painter.vline(x, top..=end, egui::Stroke::new(1.0, palette.separator));
            let at = egui::pos2(x, end + 4.0);
            label_under(&painter, at, label, font.clone(), palette.text_muted);
        }
        if let Some(unit) = unit {
            let at = egui::pos2(self.columns.right, end + 4.0);
            let font = egui::FontId::proportional(theme::TEXT_CAPTION);
            painter.text(at, egui::Align2::RIGHT_TOP, unit, font, palette.text_muted);
        }
    }

    /// Draws the channel `index` in `rect`: its name, its bar on `scale` with
    /// its limits, and its value. Its menu takes it out of the view.
    fn row(
        &self,
        ui: &egui::Ui,
        rect: egui::Rect,
        index: usize,
        (scale, state): (Option<&Scale>, &AppState),
        requests: &mut Requests,
    ) {
        let (card, channel) = (&self.cards[index], &self.channels[index]);
        let name = &self.names[index];
        let palette = theme::active_palette(ui.ctx());
        let painter = ui.painter_at(self.area);
        let id = ui.id().with(("bar_chart_row", self.view, index));
        let response = ui.interact(rect.intersect(self.area), id, egui::Sense::click());
        let said = format!("{name}: {} {}", card.value, card.unit);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, said.trim_end())
        });
        if response.hovered() {
            painter.rect_filled(rect, 0.0, palette.surface_overlay);
        }
        let color = if card.missing {
            palette.text_muted
        } else {
            palette.text_primary
        };
        let middle = |galley: &egui::Galley| rect.center().y - galley.size().y / 2.0;
        let names = self.columns.names;
        let name = line::elided(&painter, name, &name_font(), color, names.span());
        painter.galley(egui::pos2(names.min, middle(&name)), name, color);
        if let Some(scale) = scale {
            let own = state
                .display(channel)
                .map(|display| palette.channel(display));
            let own = own.unwrap_or(palette.text_secondary);
            let limits = state.limits_of(channel).bounds();
            let fill = palette.at_level(card.level, own);
            self.bar(&painter, rect, (scale, card.number), (fill, &limits));
        }
        let color = palette.at_level(card.level, color);
        let room = self.columns.right - self.columns.bars.max - PAD;
        let value = line::elided(&painter, &card.value, &value_font(), color, room);
        let at = egui::pos2(self.columns.right - value.size().x, middle(&value));
        painter.galley(at, value, color);
        response.context_menu(|ui| {
            if ui.button(REMOVE_LABEL).clicked() {
                requests.intents.push(Intent::SetChannelInView {
                    view: self.view,
                    channel: channel.clone(),
                    shown: false,
                });
                ui.close();
            }
        });
        response.on_hover_text(format!("{}\n{}", card.detail, card.time));
    }

    /// Draws the bar of `value` on `scale` in `rect`, and a line at each of the
    /// `limits` that is on the scale.
    fn bar(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        (scale, value): (&Scale, Option<f64>),
        (fill, limits): (egui::Color32, &[(f64, LimitLevel)]),
    ) {
        let palette = theme::active_palette(painter.ctx());
        let x = |value: f64| scale.x_of(value, self.columns.bars);
        let half = rect.height() * BAR / 2.0;
        let y = egui::Rangef::new(rect.center().y - half, rect.center().y + half);
        if let Some(value) = value.filter(|value| value.is_finite()) {
            let (zero, end) = (x(0.0), x(value));
            let bar = egui::Rect::from_x_y_ranges(zero.min(end)..=zero.max(end), y);
            painter.rect_filled(bar, theme::SMALL_RADIUS, fill);
        }
        let shown = |limit: f64| (scale.range.0..=scale.range.1).contains(&limit);
        for (limit, level) in limits.iter().filter(|(limit, _)| shown(*limit)) {
            let color = palette.at_level(*level, palette.text_muted);
            painter.vline(x(*limit), y.expand(3.0), egui::Stroke::new(1.5, color));
        }
        painter.vline(
            x(0.0),
            rect.y_range(),
            egui::Stroke::new(1.0, palette.text_muted),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state::testing::{channel_id, open};
    use octant_origin::Timestamp;

    #[test]
    fn a_scale_has_zero_in_it_and_round_ends() {
        let range = |low, high| Scale::of((low, high), 5).range;
        assert_eq!(range(3.0, 87.0), (0.0, 100.0));
        assert_eq!(range(-7.0, -3.0), (-8.0, 0.0));
        assert_eq!(range(0.0, 0.0), (0.0, 1.0), "nothing but zeros");
        let scale = Scale::of((0.0, 100.0), 5);
        let room = egui::Rangef::new(10.0, 110.0);
        assert!((scale.x_of(50.0, room) - 60.0).abs() < 1e-3);
        assert!(
            (scale.x_of(1e9, room) - 110.0).abs() < 1e-3,
            "it stops there"
        );
        let huge = Scale::of((-f64::MAX, f64::MAX), 5);
        assert!(huge.ticks.values.is_empty());
    }

    #[test]
    fn channels_of_one_unit_share_a_scale_and_words_stand_last() {
        let mut state = AppState::default();
        let text = "time_s,a [V],mode,b [A],c [V]\n0,1,ON,40,-9\n1,2,ON,30,4\n";
        open(&mut state, 1, "run", text);
        let ids = ["a", "mode", "b", "c"].map(|name| channel_id(&format!("run/{name}")));
        let cards = ids.each_ref().map(|id| {
            let channel = state.channel(id).unwrap();
            Card::read((channel, 0), None, Timestamp::UNIX_EPOCH)
        });
        let groups = groups(&ids, &cards, &state, 5);
        let members: Vec<_> = groups.iter().map(|group| &group.members[..]).collect();
        assert_eq!(members, [&[0, 3][..], &[2], &[1]]);
        let units: Vec<_> = groups.iter().map(|group| group.unit.as_deref()).collect();
        assert_eq!(units, [Some("V"), Some("A"), None]);
        let volts = groups[0].scale.as_ref().unwrap().range;
        assert!(volts.0 <= -9.0 && volts.1 >= 4.0, "what it held: {volts:?}");
        assert!(groups[2].scale.is_none());
    }
}
