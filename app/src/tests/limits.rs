//! # Limits Tests
//!
//! Warning and alarm limits, gauges, bars and limit lines through the real app,
//! with no GPU: the colour a card paints its value in at each level (what the
//! source says, and what the user set), the style of a card chosen in its menu
//! and kept, a gauge or bar offered only with a range, the dashed lines of a
//! plot in lanes and in an overlay and the setting that turns them off, the
//! editor in the Selection panel (a set applied, a refused one with its reason,
//! reset), what the reducer refuses, and a workspace that keeps all of it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/limits.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_card_paints_its_value_by_the_level_the_source_gives` | a recording whose channels say their limits: normal, amber, red |
//! | `limits_the_user_set_replace_the_sources_and_reset_brings_them_back` | `SetChannelLimits`: the card follows; `None` returns the source's |
//! | `the_reducer_refuses_what_a_channel_may_not_have` | an alarm inside the warning, a range with one end, an unknown channel |
//! | `a_card_style_is_chosen_in_the_menu_kept_and_dropped_with_the_card` | the menu, `SetCardStyle`, removing the channel |
//! | `a_gauge_or_bar_is_offered_only_with_a_range_and_the_menu_says_why` | a flat channel with no limits |
//! | `the_editor_applies_limits_and_says_why_it_refuses_them` | the Limits section: fields, Apply, the reason under a field, Reset |
//! | `the_editor_goes_on_with_a_channel_of_the_view_when_the_picked_one_leaves_it` | the picked channel removed from the view: the fields are the first one's |
//! | `limit_lines_are_drawn_in_lanes_and_in_an_overlay_and_the_setting_turns_them_off` | the lines' values and levels |
//! | `a_limit_line_follows_the_users_limits` | the line moves with an override |
//! | `twin_cards_are_named_by_source_and_a_single_one_is_not` | `CALM · ONE`; one source unchanged (the legend's names are tested in `plot::overlay`) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot`, `to_lanes` from `app/src/tests/mod.rs`; `START` from `app/src/tests/recorded.rs`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{recorded, Column, START};
use super::{headless, open_in_one_plot, to_lanes};
use crate::app::OctantApp;
use crate::state::limits::{LimitField, LimitSet};
use crate::state::views::CardStyle;
use crate::state::{Intent, ViewId, ViewKind};
use crate::tests::arrange::{add_cards, hide};
use crate::tests::Folder;
use crate::theme;
use crate::ui::views::limits_editor::{self, field_name};
use crate::ui::views::plot::limits::DRAWN;
use crate::ui::views::readouts::header::{CARD_MENU_LABEL, NO_RANGE_NOTE, STYLE_LABELS};
use crate::ui::views::readouts::seen::PAINTED;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::{ChannelDescription, ChannelId, LimitLevel, Limits, Timestamp};
use std::path::PathBuf;

/// Lines of a recording.
const LINES: i64 = 100;

/// Limits that a channel with `limits` says: warning above 50, alarm above 80,
/// a range of 0 to 100.
fn says() -> ChannelDescription {
    ChannelDescription {
        warning: Some(Limits::new(None, Some(50.0)).unwrap()),
        alarm: Some(Limits::new(None, Some(80.0)).unwrap()),
        range: Some(Limits::range(0.0, 100.0).unwrap()),
        ..ChannelDescription::default()
    }
}

/// Writes `name`.octrec: a channel `calm` that rises to 30, `warm` to 60 and
/// `hot` to 90, each saying its limits (see [`says`]), and `flat`, a constant
/// 5 that says none. One line every 100 ms from `START`.
pub(super) fn limited(folder: &Folder, name: &str) -> PathBuf {
    let at = |line: i64| Timestamp::from_nanos(START + line * 100_000_000);
    let rising = |name: &str, last: f64| {
        let value = |line: i64| last * line as f64 / (LINES - 1) as f64;
        Column::new(name, 0..LINES, at, value)
            .said(says())
            .unit("bar")
    };
    recorded(name)
        .run_by("Ana")
        .column(rising("calm", 30.0))
        .column(rising("warm", 60.0))
        .column(rising("hot", 90.0))
        .column(Column::new("flat", 0..LINES, at, |_| 5.0).unit("bar"))
        .write(folder, name)
}

/// The id of a channel of `limited`'s recording called `name`.
fn id(name: &str, channel: &str) -> ChannelId {
    ChannelId::parse(&format!("{name}/{channel}")).unwrap()
}

/// A harness with `limited`'s `name` open in one plot, and a readouts view
/// (id 2, active) under it holding `channels`.
fn with_cards(folder: &Folder, channels: &[&str]) -> Harness<'static, OctantApp> {
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![limited(folder, "lim")]);
    let ids: Vec<ChannelId> = channels.iter().map(|name| id("lim", name)).collect();
    add_cards(&mut harness, &ids);
    harness.run();
    harness
}

/// The colours the cards' values were last painted in, by title, after one
/// more frame.
fn painted(harness: &mut Harness<'_, OctantApp>) -> Vec<(String, egui::Color32)> {
    PAINTED.with(|painted| painted.borrow_mut().clear());
    harness.step();
    PAINTED.with(|painted| painted.borrow().clone())
}

/// The colour of the card titled `title` in `painted`.
fn colour(painted: &[(String, egui::Color32)], title: &str) -> egui::Color32 {
    painted
        .iter()
        .rev()
        .find(|(label, _)| label == title)
        .unwrap_or_else(|| panic!("no card {title}: {painted:?}"))
        .1
}

/// The lines the first plot drew in one more frame.
fn drawn_lines(harness: &mut Harness<'_, OctantApp>) -> Vec<(f64, LimitLevel)> {
    DRAWN.with(|drawn| drawn.borrow_mut().clear());
    harness.step();
    DRAWN.with(|drawn| drawn.borrow().clone())
}

/// The limits the state gives `channel` of `lim`.
fn limits_of(harness: &Harness<'_, OctantApp>, channel: &str) -> LimitSet {
    harness.state().state.limits_of(&id("lim", channel))
}

#[test]
fn a_card_paints_its_value_by_the_level_the_source_gives() {
    let folder = Folder::new("limits-levels");
    let mut harness = with_cards(&folder, &["calm", "warm", "hot", "flat"]);
    let palette = *theme::active_palette(&harness.ctx);
    let cards = painted(&mut harness);
    assert_eq!(colour(&cards, "CALM"), palette.text_primary, "30 is normal");
    assert_eq!(
        colour(&cards, "WARM"),
        palette.limit_warning,
        "60 is past 50"
    );
    assert_eq!(colour(&cards, "HOT"), palette.limit_alarm, "90 is past 80");
    assert_eq!(
        colour(&cards, "FLAT"),
        palette.text_primary,
        "no limits, normal"
    );
    assert_eq!(
        limits_of(&harness, "warm").warning,
        Some(Limits::new(None, Some(50.0)).unwrap()),
        "the state gives what the source says"
    );
}

#[test]
fn limits_the_user_set_replace_the_sources_and_reset_brings_them_back() {
    let folder = Folder::new("limits-override");
    let mut harness = with_cards(&folder, &["calm", "warm"]);
    let palette = *theme::active_palette(&harness.ctx);
    let own = LimitSet {
        warning: Some(Limits::new(Some(0.0), Some(20.0)).unwrap()),
        alarm: Some(Limits::new(None, Some(40.0)).unwrap()),
        range: None,
        ..LimitSet::default()
    };
    for channel in ["calm", "warm"] {
        harness.state_mut().state.apply(Intent::SetChannelLimits {
            channel: id("lim", channel),
            limits: Some(own),
        });
    }
    harness.run();
    // The user's set replaces the source's whole, the range included.
    assert_eq!(limits_of(&harness, "calm"), own);
    let cards = painted(&mut harness);
    assert_eq!(
        colour(&cards, "CALM"),
        palette.limit_warning,
        "30 is past 20"
    );
    assert_eq!(colour(&cards, "WARM"), palette.limit_alarm, "60 is past 40");
    harness.state_mut().state.apply(Intent::SetChannelLimits {
        channel: id("lim", "warm"),
        limits: None,
    });
    harness.run();
    assert_eq!(
        limits_of(&harness, "warm"),
        LimitSet::of_meta(
            harness
                .state()
                .state
                .channel(&id("lim", "warm"))
                .unwrap()
                .meta()
        )
    );
    let cards = painted(&mut harness);
    assert_eq!(
        colour(&cards, "WARM"),
        palette.limit_warning,
        "the source's again"
    );
    assert_eq!(
        colour(&cards, "CALM"),
        palette.limit_warning,
        "calm keeps its own"
    );
}

#[test]
fn the_reducer_refuses_what_a_channel_may_not_have() {
    let folder = Folder::new("limits-refused");
    let mut harness = with_cards(&folder, &["calm"]);
    let before = limits_of(&harness, "calm");
    let refused = [
        // The alarm inside the warning.
        LimitSet {
            warning: Some(Limits::new(None, Some(50.0)).unwrap()),
            alarm: Some(Limits::new(None, Some(40.0)).unwrap()),
            range: None,
            ..LimitSet::default()
        },
        // A range with one end.
        LimitSet {
            range: Some(Limits::new(Some(0.0), None).unwrap()),
            ..LimitSet::default()
        },
    ];
    for set in refused {
        harness.state_mut().state.apply(Intent::SetChannelLimits {
            channel: id("lim", "calm"),
            limits: Some(set),
        });
        assert_eq!(limits_of(&harness, "calm"), before, "{set:?}");
    }
    // A channel that is not there has nothing to hold them.
    let unknown = id("lim", "nothing");
    harness.state_mut().state.apply(Intent::SetChannelLimits {
        channel: unknown.clone(),
        limits: Some(LimitSet::default()),
    });
    assert_eq!(
        harness.state().state.limits_of(&unknown),
        LimitSet::default()
    );
    assert!(harness.state().state.display(&unknown).is_none());
}

/// Opens the menu of the card titled `title`.
fn open_card_menu(harness: &mut Harness<'_, OctantApp>, title: &str) {
    let card = harness.get_by_label(title).rect();
    harness.hover_at(card.center());
    harness.run();
    harness.get_by_label(CARD_MENU_LABEL).click();
    harness.run();
}

#[test]
fn a_card_style_is_chosen_in_the_menu_kept_and_dropped_with_the_card() {
    let folder = Folder::new("limits-style");
    let mut harness = with_cards(&folder, &["warm"]);
    let styles = |harness: &Harness<'_, OctantApp>| {
        harness
            .state()
            .state
            .views()
            .get(ViewId(2))
            .and_then(|view| match &view.kind {
                ViewKind::Readouts(readouts) => Some(readouts.styles.clone()),
                _ => None,
            })
            .unwrap()
    };
    assert!(styles(&harness).is_empty(), "a number is no entry");
    open_card_menu(&mut harness, "WARM");
    harness.get_by_label(STYLE_LABELS[1]).click();
    harness.run();
    assert_eq!(
        styles(&harness).get(&id("lim", "warm")),
        Some(&CardStyle::Gauge)
    );
    open_card_menu(&mut harness, "WARM");
    harness.get_by_label(STYLE_LABELS[2]).click();
    harness.run();
    assert_eq!(
        styles(&harness).get(&id("lim", "warm")),
        Some(&CardStyle::Bar)
    );
    // Going back to a number leaves no entry.
    open_card_menu(&mut harness, "WARM");
    harness.get_by_label(STYLE_LABELS[0]).click();
    harness.run();
    assert!(styles(&harness).is_empty());
    // A style goes with its card.
    harness.state_mut().state.apply(Intent::SetCardStyle {
        view: ViewId(2),
        channel: id("lim", "warm"),
        style: CardStyle::Gauge,
    });
    // A channel the view does not show takes none.
    harness.state_mut().state.apply(Intent::SetCardStyle {
        view: ViewId(2),
        channel: id("lim", "hot"),
        style: CardStyle::Bar,
    });
    assert_eq!(styles(&harness).len(), 1);
    hide(&mut harness, ViewId(2), &["lim/warm"]);
    assert!(styles(&harness).is_empty());
}

#[test]
fn a_gauge_or_bar_is_offered_only_with_a_range_and_the_menu_says_why() {
    let folder = Folder::new("limits-no-range");
    let mut harness = with_cards(&folder, &["flat", "warm"]);
    // `flat` is a constant with no limits: no range of any kind.
    open_card_menu(&mut harness, "FLAT");
    for label in &STYLE_LABELS[1..] {
        assert!(
            harness.get_by_label(label).accesskit_node().is_disabled(),
            "{label}"
        );
    }
    assert!(!harness
        .get_by_label(STYLE_LABELS[0])
        .accesskit_node()
        .is_disabled());
    harness.get_by_label(NO_RANGE_NOTE);
    harness.key_press(egui::Key::Escape);
    harness.run();
    // `warm` has a range.
    open_card_menu(&mut harness, "WARM");
    for label in STYLE_LABELS {
        assert!(!harness.get_by_label(label).accesskit_node().is_disabled());
    }
    assert!(harness.query_by_label(NO_RANGE_NOTE).is_none());
}

#[test]
fn the_editor_goes_on_with_a_channel_of_the_view_when_the_picked_one_leaves_it() {
    let folder = Folder::new("limits-editor-left");
    let mut harness = with_cards(&folder, &["calm", "warm"]);
    harness.get_by_label(limits_editor::SECTION_TITLE).click();
    harness.run();
    let list = (
        egui::accesskit::Role::ComboBox,
        limits_editor::CHANNEL_LABEL,
    );
    harness.get_by_role_and_label(list.0, list.1).click();
    harness.run();
    let offered = harness.query_all_by_label("warm");
    offered.last().expect("the list offers it").click();
    harness.run();
    hide(&mut harness, ViewId(2), &["lim/warm"]);
    harness.run();
    type_into(&mut harness, field_name(LimitField::WarningHigh), "20");
    harness.get_by_label(limits_editor::APPLY_LABEL).click();
    harness.run();
    let high = |channel| limits_of(&harness, channel).warning.unwrap().high();
    assert_eq!(high("warm"), Some(50.0), "it is not in the view any more");
    assert_eq!(high("calm"), Some(20.0));
}

/// Types `text` into the field called `name`, in place of what it holds.
fn type_into(harness: &mut Harness<'_, OctantApp>, name: &str, text: &str) {
    harness.get_by_label(name).click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    if text.is_empty() {
        harness.key_press(egui::Key::Backspace);
    } else {
        harness.get_by_label(name).type_text(text);
    }
    harness.run();
}

#[test]
fn the_editor_applies_limits_and_says_why_it_refuses_them() {
    let folder = Folder::new("limits-editor");
    let mut harness = with_cards(&folder, &["calm", "warm"]);
    let palette = *theme::active_palette(&harness.ctx);
    harness.get_by_label(limits_editor::SECTION_TITLE).click();
    harness.run();
    // It starts from what the first channel's source says.
    harness.get_by_label(field_name(LimitField::WarningHigh));
    // A refused set: the alarm high below the warning high.
    type_into(&mut harness, field_name(LimitField::AlarmHigh), "10");
    harness.get_by_label(limits_editor::APPLY_LABEL).click();
    harness.run();
    harness.get_by_label(crate::state::limits::ALARM_HIGH_INSIDE);
    assert_eq!(
        limits_of(&harness, "calm"),
        LimitSet::of_meta(
            harness
                .state()
                .state
                .channel(&id("lim", "calm"))
                .unwrap()
                .meta()
        ),
        "nothing changed"
    );
    // Not a number.
    type_into(&mut harness, field_name(LimitField::WarningLow), "abc");
    harness.get_by_label(limits_editor::APPLY_LABEL).click();
    harness.run();
    harness.get_by_label(crate::state::limits::NOT_A_NUMBER);
    // A good set: the warning at 20, the alarm at 80, no warning low.
    type_into(&mut harness, field_name(LimitField::WarningLow), "");
    type_into(&mut harness, field_name(LimitField::WarningHigh), "20");
    type_into(&mut harness, field_name(LimitField::AlarmHigh), "80");
    harness.get_by_label(limits_editor::APPLY_LABEL).click();
    harness.run();
    assert!(harness
        .query_by_label(crate::state::limits::NOT_A_NUMBER)
        .is_none());
    let set = limits_of(&harness, "calm");
    assert_eq!(set.warning, Some(Limits::new(None, Some(20.0)).unwrap()));
    assert_eq!(set.alarm, Some(Limits::new(None, Some(80.0)).unwrap()));
    assert_eq!(
        set.range,
        Some(Limits::range(0.0, 100.0).unwrap()),
        "the range was typed"
    );
    assert!(harness
        .state()
        .state
        .display(&id("lim", "calm"))
        .unwrap()
        .limits
        .is_some());
    // The card of `calm` (30) is now past its warning.
    let cards = painted(&mut harness);
    assert_eq!(colour(&cards, "CALM"), palette.limit_warning);
    assert_eq!(
        colour(&cards, "WARM"),
        palette.limit_warning,
        "warm kept its own"
    );
    // Reset brings the source's back and the fields with it.
    harness.get_by_label(limits_editor::RESET_LABEL).click();
    harness.run();
    assert!(harness
        .state()
        .state
        .display(&id("lim", "calm"))
        .unwrap()
        .limits
        .is_none());
    let cards = painted(&mut harness);
    assert_eq!(colour(&cards, "CALM"), palette.text_primary);
}

#[test]
fn limit_lines_are_drawn_in_lanes_and_in_an_overlay_and_the_setting_turns_them_off() {
    let folder = Folder::new("limits-lines");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![limited(&folder, "lim")]);
    // An overlay: the three channels share an axis; each limit once.
    let mut lines = drawn_lines(&mut harness);
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(
        lines,
        vec![(50.0, LimitLevel::Warning), (80.0, LimitLevel::Alarm)]
    );
    // In lanes the channels of one unit share a lane, which draws their lines
    // once: the same two.
    to_lanes(&mut harness);
    let mut stacked = drawn_lines(&mut harness);
    stacked.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(stacked, lines);
    // The setting.
    harness.state_mut().state.apply(Intent::SetLimitLines {
        view: ViewId(1),
        shown: false,
    });
    harness.run();
    assert!(drawn_lines(&mut harness).is_empty());
    harness.state_mut().state.apply(Intent::SetLimitLines {
        view: ViewId(1),
        shown: true,
    });
    harness.run();
    assert!(!drawn_lines(&mut harness).is_empty());
}

#[test]
fn a_limit_line_follows_the_users_limits() {
    let folder = Folder::new("limits-line-moves");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![limited(&folder, "lim")]);
    for channel in ["calm", "warm", "hot"] {
        harness.state_mut().state.apply(Intent::SetChannelLimits {
            channel: id("lim", channel),
            limits: Some(LimitSet {
                warning: Some(Limits::new(None, Some(70.0)).unwrap()),
                alarm: None,
                range: None,
                ..LimitSet::default()
            }),
        });
    }
    harness.run();
    assert_eq!(
        drawn_lines(&mut harness),
        vec![(70.0, LimitLevel::Warning)],
        "one line, at the user's limit, and none of the source's"
    );
}

/// A harness with the `sources` open and a readouts view of each one's `calm`.
fn calm_cards(folder: &Folder, sources: &[&str]) -> Harness<'static, OctantApp> {
    let mut harness = headless();
    open_in_one_plot(
        &mut harness,
        sources.iter().map(|name| limited(folder, name)).collect(),
    );
    let ids: Vec<ChannelId> = sources.iter().map(|name| id(name, "calm")).collect();
    add_cards(&mut harness, &ids);
    harness.run();
    harness
}

#[test]
fn twin_cards_are_named_by_source_and_a_single_one_is_not() {
    let folder = Folder::new("limits-twins");
    // One source: the plain title.
    let harness = calm_cards(&folder, &["one"]);
    harness.get_by_label("CALM");
    assert!(harness.query_by_label("CALM · ONE").is_none());
    // The same channel of two sources: told apart by the source.
    let harness = calm_cards(&folder, &["one", "two"]);
    harness.get_by_label("CALM · ONE");
    harness.get_by_label("CALM · TWO");
}
