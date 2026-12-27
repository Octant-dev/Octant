//! # Alerts View
//!
//! Draws a list of alerts: when a channel was outside its limits, how far and
//! for how long, and when a source sent nothing, the newest at the top. A click on one takes the other views to
//! its time; a button says that it was seen.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/alerts.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws a list in an area; pushes [`Intent::GoToAlert`], [`Intent::AcknowledgeAlert`], [`Intent::AcknowledgeAlerts`] and [`Intent::SetAlertsListed`] |
//! | [`open`] | fn | the intent that shows a list: the one that is open, else a new one |
//! | [`count_text`] | fn | how many alerts wait, in words |
//! | [`Details`] | struct | what a row says of an alert |
//! | [`ALL_LABEL`], [`WAITING_LABEL`], [`ACKNOWLEDGE_LABEL`], [`ACKNOWLEDGE_ALL_LABEL`] | const | the controls' words, also their accessible names |
//!
//! ```text
//! 1 alert waits, of 2                    [All|Waiting]  [Acknowledge all]
//! ┌───────────┬──────────────┬─────────────────┬─────────┬─────────────┐
//! │ ■ 150.000 │ temp · rig   │ 44.0 C  over 40 │ 1.9 s   │ Acknowledge │
//! │ □  60.000 │ temp · rig   │ 35.0 C  over 30 │ 3.9 s   │             │
//! └───────────┴──────────────┴─────────────────┴─────────┴─────────────┘
//! ```
//!
//! ## Design
//!
//! **Only what is in sight is drawn.** The order is kept from frame to frame and
//! made again when the alerts change ([`crate::state::alerts::Alerts::revision`]) or a source is
//! moved; a frame reads the state for the rows in sight only.
//!
//! **A row stays under the pointer.** When newer alerts come in at the top of a
//! list that was scrolled down, it scrolls by as much, so that a click does not
//! land on another one.
//!
//! **Not by color alone.** A filled square waits, an outlined one was seen; a
//! row's name says the level in words.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AlertsView`]; [`AppState`] (the alerts, channels, limits, offsets); [`to_view`]; [`super::plot::text::time_text`]; [`super::plot::text::number_with_unit`]; [`Palette::at_level`](crate::theme::Palette::at_level); [`button`], [`note`]; [`crate::theme`] |
//! | Used by | [`super::show`] (the kind's arm); the top bar and the search field ([`open`], [`count_text`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::plot::text::{number_with_unit, time_text};
use crate::requests::Requests;
use crate::state::alerts::{Alert, AlertId, Cause, Quiet};
use crate::state::align::to_view;
use crate::state::state_levels;
use crate::state::views::AlertsView;
use crate::state::{AppState, Intent, Place, ViewId, ViewKind};
use crate::theme::{self, Palette};
use crate::ui::format;
use crate::ui::widgets::{button, note, scroll};
use eframe::egui;
use octant_origin::watch::Excursion;
use octant_origin::{Channel, ChannelId, LimitLevel, Timestamp};
use std::sync::Arc;

/// The choice of every alert.
pub(crate) const ALL_LABEL: &str = "All";
/// The choice of those that wait.
pub(crate) const WAITING_LABEL: &str = "Waiting";
/// The button that says an alert was seen.
pub(crate) const ACKNOWLEDGE_LABEL: &str = "Acknowledge";
/// The button that says all of them were.
pub(crate) const ACKNOWLEDGE_ALL_LABEL: &str = "Acknowledge all";
/// What a list says when no channel has limits.
pub(crate) const NO_LIMITS_TEXT: &str =
    "No channel has limits yet: a device file gives them, or the Selection panel";
/// What it says when no channel was outside its limits.
pub(crate) const NO_ALERTS_TEXT: &str = "No alerts: every channel has stayed within its limits";
/// What a row says in place of a value when none came.
pub(crate) const NO_DATA_TEXT: &str = "No data";
/// What it says when all were seen.
pub(crate) const NONE_WAITS_TEXT: &str = "No alert waits";

/// Height of the controls above the rows.
const HEAD_HEIGHT: f32 = 34.0;
/// Height of a row.
const ROW_HEIGHT: f32 = 26.0;
/// Space between a row's text and its edges.
const PAD: f32 = 10.0;
/// Side of the square that says the level.
const MARK: f32 = 8.0;
/// Width of the times, from the square.
const TIME_WIDTH: f32 = 92.0;
/// Width of the farthest values, and from which width of the list they are
/// shown.
const FAR: (f32, f32) = (190.0, 440.0);
/// The same for how long each lasted.
const LASTED: (f32, f32) = (92.0, 560.0);
/// Width of the last column, which has the buttons.
const BUTTON_WIDTH: f32 = 92.0;

/// The rows of a list, and what they were made from.
#[derive(Clone, Default)]
struct Listing {
    /// The alerts' revision, whether only those that wait are listed, and how
    /// far each source is moved.
    made_from: Option<(u64, bool, Vec<i64>)>,
    /// The alerts, the newest first.
    rows: Arc<Vec<AlertId>>,
    /// How far it was scrolled at the last frame, points.
    scrolled: f32,
}

impl Listing {
    /// Returns the rows of `list` as the state has them now, and how far to
    /// scroll when that is not as far as before.
    fn renewed(self, list: AlertsView, state: &AppState) -> (Self, Option<f32>) {
        let alerts = state.alerts();
        let moved = state.sources().iter().map(|source| source.offset_ns);
        let made_from = Some((alerts.revision(), list.only_waiting, moved.collect()));
        if self.made_from == made_from {
            return (self, None);
        }
        let listed = alerts
            .iter()
            .filter(|alert| !(list.only_waiting && alert.acknowledged));
        let mut rows: Vec<(Timestamp, AlertId)> = listed
            .map(|alert| {
                let offset = state.source_offset(alert.source());
                (to_view(alert.from(), offset), alert.id())
            })
            .collect();
        rows.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let rows: Vec<AlertId> = rows.into_iter().map(|(_, id)| id).collect();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a list's rows, in points"
        )]
        let scroll = {
            let top = (self.scrolled / ROW_HEIGHT) as usize;
            let was = self.rows.get(top).filter(|_| self.scrolled > 0.0);
            let is = was.and_then(|id| rows.iter().position(|row| row == id));
            is.filter(|is| *is != top)
                .map(|is| self.scrolled + (is as f32 - top as f32) * ROW_HEIGHT)
        };
        let renewed = Self {
            made_from,
            rows: Arc::new(rows),
            scrolled: self.scrolled,
        };
        (renewed, scroll)
    }
}

/// What a row says of an alert.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Details {
    /// When it began, as the views show it.
    pub(crate) time: String,
    /// The channel, or the source when all of it was silent; a channel with its
    /// source when there are several.
    pub(crate) whose: String,
    /// Whether nothing came, and not a value outside the limits.
    pub(crate) silent: bool,
    /// The value that was farthest outside or the state it was in, or that there
    /// was none.
    pub(crate) farthest: String,
    /// The limit it passed: `over 40`.
    pub(crate) limit: String,
    /// How long it lasted: `1.9 s`, or `1.9 s, not over`.
    pub(crate) lasted: String,
    /// The level in words.
    pub(crate) level: &'static str,
}

impl Details {
    /// Returns what there is to say of `alert`.
    pub(crate) fn of(alert: &Alert<'_>, state: &AppState) -> Self {
        let from = to_view(alert.from(), state.source_offset(alert.source()));
        let origin = state.time().map_or(from, |time| *time.extent().start());
        let lasted = alert.until().duration_since(alert.from());
        let lasted = format!("{:.1} s", lasted.as_secs_f64());
        let (whose, silent, (farthest, limit)) = match alert.cause {
            Cause::Limits(channel, excursion) => {
                let whose = label_of(channel, state).to_owned();
                (Some(whose), false, passed(channel, &excursion, state))
            }
            Cause::Silence(_, quiet) => {
                let what = (NO_DATA_TEXT.to_owned(), String::new());
                (labels_of(quiet, state), true, what)
            }
        };
        let source = alert.source();
        Self {
            time: time_text(from, origin),
            whose: match whose {
                Some(label) if state.sources().len() == 1 => label,
                Some(label) => format!("{label} \u{b7} {source}"),
                None => source.to_owned(),
            },
            silent,
            farthest,
            limit,
            lasted: if alert.is_over() {
                lasted
            } else {
                format!("{lasted}, not over")
            },
            level: match alert.level() {
                LimitLevel::Alarm => "Alarm",
                LimitLevel::Warning | LimitLevel::Normal => "Warning",
            },
        }
    }

    /// Returns what was not as it should be: `temp 45.00, over 40.00`, or
    /// `No data from board`.
    pub(crate) fn short(&self) -> String {
        if self.silent {
            return format!("{NO_DATA_TEXT} from {}", self.whose);
        }
        let limit = if self.limit.is_empty() { "" } else { ", " };
        format!("{} {}{limit}{}", self.whose, self.farthest, self.limit)
    }

    /// Returns all of it in a line, the row's accessible name:
    /// `Alarm: temp at 150.000 s`, or `Warning: No data from board at 150.000 s`.
    pub(crate) fn name(&self) -> String {
        let short = self.silent.then(|| self.short());
        let what = short.as_ref().unwrap_or(&self.whose);
        format!("{}: {what} at {} s", self.level, self.time)
    }
}

/// Returns what `channel` is called.
fn label_of<'a>(channel: &'a ChannelId, state: &'a AppState) -> &'a str {
    let known = state.channel(channel);
    known.map_or(channel.name(), Channel::label)
}

/// Returns what the channels of `quiet` are called: `alt`, `alt and vz` or
/// `alt and 5 more`; nothing when it is all of a source.
fn labels_of(quiet: &Quiet, state: &AppState) -> Option<String> {
    let (first, others) = quiet.channels.split_first()?;
    let first = label_of(first, state);
    Some(match others {
        [] => first.to_owned(),
        [second] => format!("{first} and {}", label_of(second, state)),
        _ => format!("{first} and {} more", format::count(others.len())),
    })
}

/// Returns the value of `channel` that was farthest outside in `excursion`, and
/// the limit it passed: `over 40`; the state an on/off or state channel was in,
/// and no limit.
fn passed(channel: &ChannelId, excursion: &Excursion, state: &AppState) -> (String, String) {
    let known = state.channel(channel);
    if let Some(entered) = known.and_then(|known| state_entered(known, excursion)) {
        return (entered.to_owned(), String::new());
    }
    let limits = state.limits_of(channel);
    let passed = match excursion.level {
        LimitLevel::Alarm => limits.alarm,
        LimitLevel::Warning | LimitLevel::Normal => limits.warning,
    };
    let under = passed.and_then(|limits| limits.low());
    let under = under.filter(|low| excursion.worst < *low);
    let over = passed.and_then(|limits| limits.high());
    let limit = match (under, over) {
        (Some(low), _) => format!("under {}", number_with_unit(low, None)),
        (None, Some(high)) => format!("over {}", number_with_unit(high, None)),
        (None, None) => String::new(),
    };
    let unit = state.channel(channel).and_then(Channel::unit);
    (number_with_unit(excursion.worst, unit), limit)
}

/// Returns the name of the state `channel` was in; `None` for a number.
fn state_entered<'a>(channel: &'a Channel, excursion: &Excursion) -> Option<&'a str> {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a state's code, which was made a number"
    )]
    let code = excursion.worst as u32;
    Some(state_levels::name_of(channel, code)).filter(|name| !name.is_empty())
}

/// Returns how many alerts wait, in words: `1 alert`, `12 alerts`.
pub(crate) fn count_text(count: usize) -> String {
    let word = if count == 1 { "alert" } else { "alerts" };
    format!("{} {word}", format::count(count))
}

/// Returns the intent that shows a list of alerts: the one that is open, else a
/// new one beside the active view.
pub(crate) fn open(state: &AppState) -> Intent {
    let views = state.views();
    let known = views
        .iter()
        .find(|view| matches!(view.kind, ViewKind::Alerts(_)));
    known.map_or_else(
        || Intent::AddView {
            kind: ViewKind::Alerts(AlertsView::default()),
            place: Place::Tab(views.active().id),
        },
        |view| Intent::SetActiveView(view.id),
    )
}

/// Draws the list `list` of the view `view` in `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    list: AlertsView,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter_at(area)
        .rect_filled(area, 0.0, palette.plot_background);
    let (head, body) = area.split_top_bottom_at_y(area.top() + HEAD_HEIGHT);
    let id = egui::Id::new(("alerts_listing", view));
    let listing: Listing = ui.ctx().data(|data| data.get_temp(id)).unwrap_or_default();
    let (mut listing, scroll) = listing.renewed(list, state);

    controls(ui, head, view, list, state, requests);
    if listing.rows.is_empty() {
        let text = if state.alerts().total() > 0 {
            NONE_WAITS_TEXT
        } else if state.alerts().watched() == 0 {
            NO_LIMITS_TEXT
        } else {
            NO_ALERTS_TEXT
        };
        note::hint(ui, body, text);
    } else {
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(body));
        inside.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let mut scrolling = egui::ScrollArea::vertical()
            .id_salt(id)
            .auto_shrink([false, false]);
        if let Some(scroll) = scroll {
            scrolling = scrolling.vertical_scroll_offset(scroll);
        }
        let rows = Arc::clone(&listing.rows);
        let shown = scrolling.show_rows(&mut inside, ROW_HEIGHT, rows.len(), |ui, range| {
            for alert in rows[range].iter().filter_map(|id| state.alerts().get(id)) {
                row(ui, &alert, state, palette, requests);
            }
        });
        scroll::name(ui.ctx(), &shown, "the alerts");
        listing.scrolled = shown.state.offset.y;
    }
    ui.ctx().data_mut(|data| data.insert_temp(id, listing));
}

/// Draws what is above the rows: how many there are, which are listed and the
/// button for all of them.
fn controls(
    ui: &mut egui::Ui,
    head: egui::Rect,
    view: ViewId,
    list: AlertsView,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter_at(head).hline(
        head.x_range(),
        head.bottom() - 0.5,
        egui::Stroke::new(1.0_f32, palette.separator),
    );
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let inside = head.shrink2(egui::vec2(PAD, 0.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inside).layout(layout));
    let (waiting, total) = (state.alerts().waiting(), state.alerts().total());
    let all = egui::Button::new(egui::RichText::new(ACKNOWLEDGE_ALL_LABEL).size(theme::TEXT_LABEL));
    if ui.add_enabled(waiting.count > 0, all).clicked() {
        requests.intents.push(Intent::AcknowledgeAlerts);
    }
    button::segments(&mut ui, |ui| {
        // From right to left, as the controls are.
        for (only_waiting, label) in [(true, WAITING_LABEL), (false, ALL_LABEL)] {
            let chosen = list.only_waiting == only_waiting;
            if button::segment(ui, chosen, label, label).clicked() {
                requests
                    .intents
                    .push(Intent::SetAlertsListed { view, only_waiting });
            }
        }
    });
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let text = match (waiting.count, total) {
            (_, 0) => String::new(),
            (0, _) => count_text(total),
            _ => format!(
                "{} waiting, of {}",
                format::count(waiting.count),
                format::count(total)
            ),
        };
        let dropped = state.alerts().dropped();
        let text = theme::small(text, palette.text_secondary);
        let label = ui.add(egui::Label::new(text).truncate());
        if dropped > 0 {
            label.on_hover_text(format!("{} older were not kept", count_text(dropped)));
        }
    });
}

/// Draws one alert.
fn row(
    ui: &mut egui::Ui,
    alert: &Alert<'_>,
    state: &AppState,
    palette: &Palette,
    requests: &mut Requests,
) {
    let size = egui::vec2(ui.available_width(), ROW_HEIGHT);
    let (band, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let details = Details::of(alert, state);
    let name = details.name();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    if response.clicked() {
        requests.intents.push(Intent::GoToAlert(alert.id()));
    }
    let painter = ui.painter_at(band);
    if response.hovered() {
        let fill = palette.selection_background.gamma_multiply(0.6);
        painter.rect_filled(band, 0.0, fill);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let line = egui::Stroke::new(1.0_f32, palette.separator.gamma_multiply(0.5));
    painter.hline(band.x_range(), band.bottom() - 0.5, line);

    let color = palette.at_level(alert.level(), palette.text_primary);
    let middle = band.center().y;
    let mark = egui::pos2(band.left() + PAD + MARK / 2.0, middle);
    let mark = egui::Rect::from_center_size(mark, egui::Vec2::splat(MARK));
    let (text, quiet) = if alert.acknowledged {
        let edge = egui::Stroke::new(1.0_f32, color);
        painter.rect_stroke(mark, 0.0, edge, egui::StrokeKind::Inside);
        (palette.text_secondary, palette.text_muted)
    } else {
        painter.rect_filled(mark, 0.0, color);
        (palette.text_primary, palette.text_secondary)
    };
    let write = |left: f32, right: f32, words: &str, font: egui::FontId, color| {
        let room = egui::Rect::from_x_y_ranges(left..=right.max(left), band.y_range());
        let place = egui::pos2(left, middle);
        let painter = painter.with_clip_rect(room);
        painter
            .text(place, egui::Align2::LEFT_CENTER, words, font, color)
            .right()
    };
    let mono = egui::FontId::monospace(theme::TEXT_BODY);
    let plain = egui::FontId::proportional(theme::TEXT_BODY);
    let small = egui::FontId::proportional(theme::TEXT_LABEL);
    // The times end at one place, so that they compare as numbers.
    let time = egui::pos2(mark.right() + TIME_WIDTH, middle);
    let ends = egui::Align2::RIGHT_CENTER;
    painter.text(time, ends, &details.time, mono.clone(), text);
    // From the right: the button, how long, how far; the channel has the rest.
    let mut right = band.right() - PAD - BUTTON_WIDTH;
    let button = egui::Rect::from_x_y_ranges(right..=band.right() - PAD, band.y_range());
    if band.width() >= LASTED.1 {
        right -= LASTED.0;
        let words = details.lasted.as_str();
        write(right, right + LASTED.0 - PAD, words, small.clone(), quiet);
    }
    if band.width() >= FAR.1 {
        right -= FAR.0;
        let end = right + FAR.0 - PAD;
        let color = if alert.acknowledged { quiet } else { color };
        let next = write(right, end, &details.farthest, mono, color) + 6.0;
        write(next, end, &details.limit, small, quiet);
    }
    let left = time.x + 2.0 * PAD;
    write(left, right - PAD, &details.whose, plain, text);
    if !alert.acknowledged {
        let words = egui::RichText::new(ACKNOWLEDGE_LABEL).size(theme::TEXT_LABEL);
        let seen = egui::Button::new(words).small();
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(button).layout(layout));
        if ui.add(seen).clicked() {
            requests.intents.push(Intent::AcknowledgeAlert(alert.id()));
        }
    }
}
