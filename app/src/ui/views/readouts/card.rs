//! # Readouts: Card
//!
//! What one card says: the value of its channel at a time as text, its unit,
//! path and sample time, how far out of its limits it is, and the gauge or bar
//! it is drawn with.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/card.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Card`] | struct | one card's content, read from a channel |
//! | [`Card::read`], [`Card::missing`], [`Card::named`] | fn | build it for a loaded channel at a time, or for a channel that is not loaded; `named` puts the channel as the view holds it in the footer |
//! | [`Card::looked`] | fn | gives a card its limit level, its style and its gauge |
//! | [`Card::with_source`] | fn | adds the source to its title |
//! | [`NO_VALUE_YET`] | const | what a card says of a channel with no sample |
//!
//! ## Styles and limits
//!
//! A gauge or bar spans the channel's range by the range rule of
//! [`LimitSet::card_range`]; a channel with none stays a number and the menu says
//! why. The level is found by the one check ([`octant_origin::limit_level`]) over
//! the channel's effective limits.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`], [`LimitSet`]; [`headline`]; [`Gauge`]; [`align`] (the source's offset) |
//! | Used by | [`super`] and its parts |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::gauge::Gauge;
use super::headline::headline;
use crate::state::align;
use crate::state::limits::LimitSet;
use crate::state::names::with_source;
use crate::state::views::CardStyle;
use crate::ui::views::plot::legend::NO_DATA;
use crate::ui::views::plot::text::header_seconds;
use crate::ui::widgets::Icon;
use octant_origin::{Channel, ChannelId, LimitLevel, Timestamp, Value, ValueType};

/// What a card shows for a channel with no sample, while no plot is hovered.
pub(crate) const NO_VALUE_YET: &str = "no value yet";
/// The value text of a card with nothing to show.
const NO_VALUE: &str = "—";
/// Decimals of the sample time in a card's footer.
const TIME_DECIMALS: usize = 3;

/// One card's content, read from a channel.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Card {
    /// Uppercase card title.
    pub(super) label: String,
    /// Headline value text.
    pub(super) value: String,
    /// Uppercase unit shown after the value.
    pub(super) unit: String,
    /// The channel path, shown in the footer.
    pub(super) detail: String,
    /// The sample time, `no data`, `no value yet` or `missing`, shown in the
    /// footer.
    pub(super) time: String,
    /// Header icon.
    pub(super) icon: Icon,
    /// Whether the channel is not loaded: the card is drawn muted.
    pub(super) missing: bool,
    /// Whether the channel holds numbers, also while it has none to show.
    pub(super) numeric: bool,
    /// The value, when it is a number.
    pub(super) number: Option<f64>,
    /// How far out of its limits the value is.
    pub(super) level: LimitLevel,
    /// What the card is drawn as: a gauge or a bar only with a range.
    pub(super) style: CardStyle,
    /// What the user asked for.
    pub(super) asked: CardStyle,
    /// The gauge or bar to draw, for a card drawn as one.
    pub(super) gauge: Option<Gauge>,
    /// Whether the channel has a range a gauge or bar could span.
    pub(super) ranged: bool,
}

impl Card {
    /// Reads `channel` at `at`, or at its last sample when `at` is `None`,
    /// measuring times from `origin`.
    pub(crate) fn read(
        (channel, offset_ns): (&Channel, i64),
        at: Option<Timestamp>,
        origin: Timestamp,
    ) -> Self {
        // `at` and `origin` are times of the views; the channel has its own.
        let at = at.map(|time| align::to_own(time, offset_ns));
        let origin = align::to_own(origin, offset_ns);
        let no_data = at.is_some_and(|time| !channel.has_value_at(time));
        let reading = at
            .or_else(|| channel.time_span().map(|span| *span.end()))
            .and_then(|time| channel.value_at_or_before(time))
            .filter(|_| !no_data);
        let icon = match channel.value_type() {
            ValueType::Boolean | ValueType::State => Icon::StateTimeline,
            ValueType::Float | ValueType::Integer | ValueType::Text => Icon::TimeSeries,
        };
        Self {
            label: channel.label().to_uppercase(),
            value: reading.map_or_else(
                || if no_data { NO_DATA } else { NO_VALUE }.to_owned(),
                |(_, value)| headline(value),
            ),
            unit: channel.unit().unwrap_or_default().to_uppercase(),
            detail: channel.id().as_str().to_owned(),
            time: reading.map_or_else(
                || if no_data { NO_DATA } else { NO_VALUE_YET }.to_owned(),
                |(sample, _)| header_seconds(sample.duration_since(origin), TIME_DECIMALS),
            ),
            icon,
            missing: false,
            numeric: matches!(channel.value_type(), ValueType::Float | ValueType::Integer),
            number: reading.and_then(|(_, value)| number_of(value)),
            level: LimitLevel::Normal,
            style: CardStyle::Number,
            asked: CardStyle::Number,
            gauge: None,
            ranged: false,
        }
    }

    /// Returns this card with `id`, the channel as the view holds it, in its
    /// footer: for a channel named by a header that came late, that is the
    /// name the header gave, not the id the channel was opened under.
    pub(crate) fn named(mut self, id: &ChannelId) -> Self {
        id.as_str().clone_into(&mut self.detail);
        self
    }

    /// Returns this card with its limit level, and its style and gauge for the
    /// style `asked`: a gauge or bar needs a range, by the range rule, with
    /// `seen` (the least and greatest value the channel has held) asked for
    /// only when the rule gets that far.
    pub(crate) fn looked(
        mut self,
        limits: &LimitSet,
        seen: impl FnOnce() -> Option<(f64, f64)>,
        asked: CardStyle,
    ) -> Self {
        self.asked = asked;
        self.level = self
            .number
            .map_or(LimitLevel::Normal, |value| limits.level(value));
        if self.missing {
            return self;
        }
        let range = limits
            .card_range(None)
            .or_else(|| limits.card_range(seen()));
        self.ranged = range.is_some();
        if let (Some(range), true) = (range, asked != CardStyle::Number) {
            self.style = asked;
            self.gauge = Some(Gauge::new(range, self.number, limits));
        }
        self
    }

    /// Returns this card with the source of its channel after its title, to
    /// tell it from a card of the same name in another source.
    pub(crate) fn with_source(mut self, source: &str) -> Self {
        self.label = with_source(&self.label, &source.to_uppercase());
        self
    }

    /// Returns the card of a channel that is not loaded.
    pub(crate) fn missing(id: &ChannelId, text: &str) -> Self {
        Self {
            label: id.name().to_uppercase(),
            value: NO_VALUE.to_owned(),
            unit: String::new(),
            detail: id.as_str().to_owned(),
            time: text.to_owned(),
            icon: Icon::TimeSeries,
            missing: true,
            numeric: false,
            number: None,
            level: LimitLevel::Normal,
            style: CardStyle::Number,
            asked: CardStyle::Number,
            gauge: None,
            ranged: false,
        }
    }
}

/// Returns `value` as a number when it is one: a float or an integer.
fn number_of(value: Value<'_>) -> Option<f64> {
    match value {
        Value::Float(number) => Some(number),
        Value::Integer(number) => Some(number as f64),
        Value::Boolean(_) | Value::State { .. } | Value::Text(_) => None,
    }
}
