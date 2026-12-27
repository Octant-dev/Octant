//! # Find
//!
//! One box that finds a channel, a view or a command by name: the top bar's
//! search field, or Ctrl K.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/find.rs` | UI regions | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Finder`] | struct | whether the box is open, what is typed and which row is chosen |
//! | [`field()`] | fn | the top bar's field that opens it, or an icon where there is no room |
//! | [`render`] | fn | the box and its rows while it is open; carries out the row taken |
//! | [`entries`], [`matches`](fn@matches) | fn | everything there is to find, and which of it a text finds, best first |
//! | [`FIND_HINT`], [`NOTHING_FOUND`] | const | the field's text and what the box says when nothing matches |
//!
//! ## What a row does
//!
//! | Row | Taken |
//! |---|---|
//! | command | the same as its button or shortcut |
//! | setting | the change itself, or the Settings dialog when there is a value to choose |
//! | view | becomes the active view, its tab in front |
//! | channel | goes to a view that shows it, the active one first; shown nowhere, it joins the view the Sources panel's swatches act on |
//!
//! Every word typed must be in the name; upper and lower case are the same.
//! Names that begin with the text come first. Up and Down choose, Enter
//! takes, Escape or a click outside closes. Nothing is listed or compared
//! while the box is closed.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`]; [`Intent`], [`Command`], [`Requests`]; [`UiState`] (panels, the Connect form, the Settings dialog, the list of shortcuts); [`Icon`]; [`crate::theme`] |
//! | Used by | [`super::top_bar`] (the field), [`crate::app`] (the box and Ctrl K) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::pages::Turn;
use crate::requests::{Command, FileCommand, LiveCommand, Requests};
use crate::state::views::PlotView;
use crate::state::{AppState, Intent, Place, ViewId, ViewKind, WelcomePicture};
use crate::theme;
use crate::ui::widgets::field;
use crate::ui::widgets::Icon;
use crate::ui::{shortcuts, UiState};
use eframe::egui;
use octant_origin::ChannelId;

/// The field's text, also its accessible name.
pub(crate) const FIND_HINT: &str = "Find a channel, view or command";
/// The name of the field, once the box is open.
const FIND_FIELD: &str = "Find";
/// What the box says when nothing matches.
pub(crate) const NOTHING_FOUND: &str = "Nothing found";
/// What is said at the right end of a setting's row.
const SETTING: &str = "Setting";
/// Widest the field gets.
pub(crate) const FIELD_WIDTH: f32 = 360.0;
/// Narrowest it is still drawn as a field.
const FIELD_MIN_WIDTH: f32 = 230.0;
/// Height of the field.
const FIELD_HEIGHT: f32 = 28.0;
/// Width of the box.
const BOX_WIDTH: f32 = 480.0;
/// Most rows shown at once.
const MAX_ROWS: usize = 10;
/// Height of a row.
const ROW_HEIGHT: f32 = 30.0;
/// Room left and right in the field and in a row.
const PADDING: f32 = 10.0;

/// The box's state.
#[derive(Debug, Default)]
pub(crate) struct Finder {
    /// Whether it is shown.
    open: bool,
    /// What is typed.
    text: String,
    /// The row Enter takes.
    chosen: usize,
}

impl Finder {
    /// Opens the box, empty; or closes it when it is open.
    pub(crate) fn toggle(&mut self) {
        *self = Self {
            open: !self.open,
            ..Self::default()
        };
    }

    /// Returns whether the box is open.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Closes it.
    pub(crate) fn close(&mut self) {
        self.open = false;
    }
}

/// What taking a row does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Run a file or live command.
    Run(Command),
    /// Change the state.
    Apply(Intent),
    /// Open the Connect form.
    Connect,
    /// Open the Settings dialog.
    Settings,
    /// Open the list of shortcuts.
    Shortcuts,
    /// Hide or show the Sources panel.
    Sources,
    /// Hide or show the timeline.
    Timeline,
    /// Hide or show the Selection panel.
    Selection,
    /// Make this view the active one.
    View(ViewId),
    /// Go to this channel.
    Channel(ChannelId),
}

/// One thing to find.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    /// Its name.
    pub(crate) name: String,
    /// What is said at the row's right end: a shortcut, a kind or a source.
    pub(crate) detail: String,
    /// What taking it does.
    pub(crate) action: Action,
}

/// Returns the entry called `name`.
fn entry(name: &str, detail: &str, action: Action) -> Entry {
    Entry {
        name: name.to_owned(),
        detail: detail.to_owned(),
        action,
    }
}

/// Returns everything there is to find in `state`: commands, views, channels.
pub(crate) fn entries(state: &AppState) -> Vec<Entry> {
    let mut all = vec![
        entry(
            "Open a recording\u{2026}",
            &shortcuts::text(shortcuts::OPEN),
            Action::Run(FileCommand::ChooseFiles.into()),
        ),
        entry(
            "Connect a live source\u{2026}",
            &shortcuts::text(shortcuts::CONNECT),
            Action::Connect,
        ),
    ];
    let open = !super::workspace::is_welcome(state);
    if open {
        all.extend([
            entry(
                "Save the workspace",
                &shortcuts::text(shortcuts::SAVE),
                Action::Run(FileCommand::SaveWorkspace.into()),
            ),
            entry(
                "Save the workspace as\u{2026}",
                &shortcuts::text(shortcuts::SAVE_AS),
                Action::Run(FileCommand::SaveWorkspaceAs.into()),
            ),
            entry(
                super::source_explorer::add_menu::MENU_LAYOUT,
                "",
                Action::Run(FileCommand::ChooseLayout.into()),
            ),
            entry(
                crate::ui::dock::tabs::NEW_FROM_TEMPLATE_LABEL,
                "",
                Action::Run(FileCommand::ChooseTemplate(state.views().active().id).into()),
            ),
            entry(
                "Add a plot",
                "",
                Action::Apply(Intent::AddView {
                    kind: ViewKind::Plot(PlotView::overlay()),
                    place: Place::Tab(state.views().active().id),
                }),
            ),
            entry(
                "Show the alerts",
                "",
                Action::Apply(crate::ui::views::alerts::open(state)),
            ),
            entry(
                super::pages::NEW_LABEL,
                "",
                Action::Apply(super::pages::new_page()),
            ),
        ]);
        all.extend(page_turns(state));
        all.extend([
            entry("Hide or show Sources", "", Action::Sources),
            entry("Hide or show the timeline", "", Action::Timeline),
            entry("Hide or show Selection", "", Action::Selection),
        ]);
    }
    all.extend(app_commands(state));
    if open {
        let views = state.views().iter();
        all.extend(views.map(|view| {
            let title = crate::ui::views::plot::tab_title(view, state);
            entry(&title, "View", Action::View(view.id))
        }));
    }
    let sources = state.sources().iter();
    all.extend(sources.flat_map(|source| {
        source
            .channels
            .iter()
            .map(|channel| Entry {
                name: channel.label().to_owned(),
                detail: source.name.clone(),
                action: Action::Channel(channel.id().clone()),
            })
            .collect::<Vec<_>>()
    }));
    // Last, so that they are not in the way of what is looked at.
    all.push(entry(
        super::settings_dialog::LIVE_MEMORY,
        SETTING,
        Action::Settings,
    ));
    all.extend(welcome_pictures(state));
    all
}

/// Returns the entries that are about Octant itself.
fn app_commands(state: &AppState) -> [Entry; 4] {
    let scheme = state.color_scheme();
    [
        entry(
            super::top_bar::theme_toggle_label(scheme),
            SETTING,
            Action::Apply(Intent::SetColorScheme(scheme.toggled())),
        ),
        entry("Settings", "", Action::Settings),
        entry(
            super::shortcuts_dialog::SHORTCUTS,
            &shortcuts::text(shortcuts::KEYS),
            Action::Shortcuts,
        ),
        entry(
            "Open the recordings folder",
            "",
            Action::Run(LiveCommand::OpenRecordingsFolder.into()),
        ),
    ]
}

/// Returns the entries that choose another picture of the welcome page, of those
/// the theme has.
fn welcome_pictures(state: &AppState) -> impl Iterator<Item = Entry> {
    let scheme = state.color_scheme();
    let shown = state.welcome_picture().shown_in(scheme);
    WelcomePicture::ALL
        .into_iter()
        .filter(move |picture| picture.is_for(scheme) && *picture != shown)
        .map(|picture| Entry {
            name: format!("Welcome picture: {}", picture.name()),
            detail: SETTING.to_owned(),
            action: Action::Apply(Intent::SetWelcomePicture(picture)),
        })
}

/// Returns the entries that turn to the page before and the one after, while
/// there is one.
fn page_turns(state: &AppState) -> impl Iterator<Item = Entry> + use<'_> {
    let turns = [
        (
            super::pages::PREVIOUS_LABEL,
            shortcuts::PAGE_BEFORE,
            Turn::Back,
        ),
        (super::pages::NEXT_LABEL, shortcuts::PAGE_AFTER, Turn::On),
    ];
    turns.into_iter().filter_map(|(name, keys, way)| {
        let intent = super::pages::turn(state, way)?;
        Some(Entry {
            name: name.to_owned(),
            detail: shortcuts::text(keys),
            action: Action::Apply(intent),
        })
    })
}

/// Returns the entries `text` finds, best first: those whose name begins with
/// it, then those with every word in the name, then those with a word in the
/// source's name. No text finds everything, in order.
pub(crate) fn matches(all: Vec<Entry>, text: &str) -> Vec<Entry> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return all;
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut found: Vec<(u8, Entry)> = all
        .into_iter()
        .filter_map(|entry| {
            let name = entry.name.to_lowercase();
            let rank = if name.starts_with(&text) {
                0
            } else if words.iter().all(|word| name.contains(word)) {
                1
            } else {
                // A channel is also found as `source channel`.
                let detail = entry.detail.to_lowercase();
                let source = matches!(entry.action, Action::Channel(_));
                let everywhere = words
                    .iter()
                    .all(|word| name.contains(word) || (source && detail.contains(word)));
                if !everywhere {
                    return None;
                }
                2
            };
            Some((rank, entry))
        })
        .collect();
    // Stable: equal ranks keep their order.
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, entry)| entry).collect()
}

/// Shows the field that opens the box, centered on `center` inside `free`;
/// where that is too narrow, an icon at its right end. Returns the rectangle
/// taken.
pub(crate) fn field(
    ui: &mut egui::Ui,
    free: egui::Rect,
    center: egui::Pos2,
    finder: &mut Finder,
) -> egui::Rect {
    let palette = theme::active_palette(ui.ctx());
    let whole = free.width() >= FIELD_MIN_WIDTH;
    let width = if whole {
        free.width().min(FIELD_WIDTH)
    } else {
        FIELD_HEIGHT
    };
    let half = width / 2.0;
    let middle = if whole {
        center.x.clamp(
            free.left() + half,
            (free.right() - half).max(free.left() + half),
        )
    } else {
        free.right() - half
    };
    let rect = egui::Rect::from_center_size(
        egui::pos2(middle, center.y),
        egui::vec2(width, FIELD_HEIGHT),
    );
    let response = ui.interact(rect, ui.id().with("find_field"), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), FIND_HINT)
    });
    let ink = if response.hovered() {
        palette.text_secondary
    } else {
        palette.text_muted
    };
    if whole {
        ui.painter().rect(
            rect,
            theme::CONTROL_RADIUS,
            palette.plot_background,
            egui::Stroke::new(1.0_f32, palette.border_strong),
            egui::StrokeKind::Inside,
        );
        let icon = egui::pos2(rect.left() + PADDING + theme::ICON_SIZE / 2.0, center.y);
        Icon::Search.paint(ui, icon, theme::ICON_SIZE, ink);
        let font = egui::FontId::proportional(theme::TEXT_BODY);
        let text = egui::pos2(icon.x + theme::ICON_SIZE / 2.0 + 8.0, center.y);
        let painter = ui.painter_at(rect);
        painter.text(
            text,
            egui::Align2::LEFT_CENTER,
            FIND_HINT,
            font.clone(),
            ink,
        );
        if rect.width() > FIELD_WIDTH - 60.0 {
            let end = egui::pos2(rect.right() - PADDING, center.y);
            let keys = shortcuts::text(shortcuts::FIND);
            painter.text(end, egui::Align2::RIGHT_CENTER, keys, font, ink);
        }
    } else {
        Icon::Search.paint(ui, rect.center(), theme::ICON_SIZE, ink);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            theme::CONTROL_RADIUS,
            egui::Stroke::new(1.5_f32, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    if response
        .on_hover_text(shortcuts::text(shortcuts::FIND))
        .clicked()
    {
        finder.toggle();
    }
    rect
}

/// Draws the box while it is open, below the top bar's middle, and carries
/// out the row taken.
pub(crate) fn render(
    context: &egui::Context,
    state: &AppState,
    ui_state: &mut UiState,
    requests: &mut Requests,
) {
    if !ui_state.finder.open {
        return;
    }
    // Taken before the text field sees them.
    let (up, down, enter) = context.input_mut(|input| {
        let none = egui::Modifiers::NONE;
        (
            input.consume_key(none, egui::Key::ArrowUp),
            input.consume_key(none, egui::Key::ArrowDown),
            input.consume_key(none, egui::Key::Enter),
        )
    });
    let palette = theme::active_palette(context);
    let screen = context.content_rect();
    let width = BOX_WIDTH.min(screen.width() - 24.0);
    let at = egui::pos2(screen.center().x - width / 2.0, screen.top() + 6.0);
    let mut taken = None;
    let shown = egui::Area::new(egui::Id::new("find_box"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(palette.panel_background_alt)
                .stroke(egui::Stroke::new(1.0_f32, palette.border_strong))
                .corner_radius(theme::SHEET_RADIUS)
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(width - 18.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    taken = contents(ui, state, &mut ui_state.finder, (up, down, enter));
                });
        });
    // The click that opened the box is over by the time it is first drawn.
    let outside = context.input(|input| {
        input.pointer.any_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|pointer| !shown.response.rect.contains(pointer))
    });
    if let Some(action) = taken {
        ui_state.finder.open = false;
        carry_out(action, state, ui_state, requests);
    } else if outside {
        ui_state.finder.open = false;
    }
}

/// Draws the text field and the rows; returns what the row taken does.
fn contents(
    ui: &mut egui::Ui,
    state: &AppState,
    finder: &mut Finder,
    (up, down, enter): (bool, bool, bool),
) -> Option<Action> {
    let palette = theme::active_palette(ui.ctx());
    let edit = egui::TextEdit::singleline(&mut finder.text)
        .hint_text(FIND_HINT)
        .desired_width(f32::INFINITY)
        .margin(egui::Margin::symmetric(8, 6));
    let edit = field::text(ui, FIND_FIELD, edit);
    edit.request_focus();
    if edit.changed() {
        finder.chosen = 0;
    }
    ui.add_space(4.0);
    let found = matches(entries(state), &finder.text);
    let shown = found.len().min(MAX_ROWS);
    if shown == 0 {
        ui.label(theme::body(NOTHING_FOUND, palette.text_muted));
        return None;
    }
    // Up from the first row is the last, and down from the last the first.
    if down {
        finder.chosen = (finder.chosen + 1) % shown;
    }
    if up {
        finder.chosen = (finder.chosen + shown - 1) % shown;
    }
    finder.chosen = finder.chosen.min(shown - 1);
    let moved = ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO);
    let mut taken = None;
    for (index, entry) in found.iter().take(shown).enumerate() {
        let response = row(ui, entry, index == finder.chosen);
        // The pointer chooses only as it moves, so it does not hold the
        // choice while the arrow keys move it.
        if moved && response.hovered() {
            finder.chosen = index;
        }
        if response.clicked() || (enter && index == finder.chosen) {
            taken = Some(entry.action.clone());
        }
    }
    if found.len() > shown {
        ui.label(theme::small(
            format!("{} more: keep typing", found.len() - shown),
            palette.text_muted,
        ));
    }
    taken
}

/// Draws one row: the name, and its detail at the right end.
fn row(ui: &mut egui::Ui, entry: &Entry, chosen: bool) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let size = egui::vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        let name = format!("Go to {}", entry.name);
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), chosen, name)
    });
    if chosen {
        ui.painter()
            .rect_filled(rect, theme::CONTROL_RADIUS, palette.selection_background);
    }
    let cut = |text: &str, color: egui::Color32, width: f32| {
        let font = egui::FontId::proportional(theme::TEXT_BODY);
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
        ui.painter().layout_job(job)
    };
    let room = rect.width() - 2.0 * PADDING;
    let detail = cut(&entry.detail, palette.text_muted, room / 2.0);
    let name = cut(
        &entry.name,
        palette.text_primary,
        room - detail.size().x - PADDING,
    );
    let top = |galley: &egui::Galley| rect.center().y - galley.size().y / 2.0;
    let end = egui::pos2(rect.right() - PADDING - detail.size().x, top(&detail));
    let start = egui::pos2(rect.left() + PADDING, top(&name));
    ui.painter().galley(start, name, palette.text_primary);
    ui.painter().galley(end, detail, palette.text_muted);
    response
}

/// Carries out `action`.
fn carry_out(action: Action, state: &AppState, ui_state: &mut UiState, requests: &mut Requests) {
    let panels = &mut ui_state.panels;
    match action {
        Action::Run(command) => requests.run(command),
        Action::Apply(intent) => requests.intents.push(intent),
        Action::Connect => ui_state.connect.show(),
        Action::Settings => ui_state.settings_dialog.show(),
        Action::Shortcuts => ui_state.shortcuts_dialog.show(),
        Action::Sources => panels.sources = !panels.sources,
        Action::Timeline => panels.timeline = !panels.timeline,
        Action::Selection => panels.selection = !panels.selection,
        Action::View(id) => requests.intents.push(Intent::SetActiveView(id)),
        Action::Channel(id) => requests.intents.push(go_to(state, id)),
    }
}

/// Returns what shows `channel`: going to a view that has it, the active one
/// first, or adding it to the view the swatches act on.
fn go_to(state: &AppState, channel: ChannelId) -> Intent {
    let views = state.views();
    let target = views.data_view();
    std::iter::once(target)
        .chain(views.iter())
        .find(|view| {
            view.kind
                .channels()
                .is_some_and(|shown| shown.contains(&channel))
        })
        .map_or(
            Intent::SetChannelInView {
                view: target.id,
                channel,
                shown: true,
            },
            |view| Intent::SetActiveView(view.id),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(source: &str, name: &str) -> Entry {
        Entry {
            name: name.to_owned(),
            detail: source.to_owned(),
            action: Action::Channel(ChannelId::parse(&format!("{source}/{name}")).unwrap()),
        }
    }

    #[test]
    fn names_that_begin_with_the_text_come_first_and_every_word_must_match() {
        let all = vec![
            channel("stand_a", "tank_p"),
            channel("stand_a", "p_tank"),
            channel("stand_b", "Tank_T"),
            channel("stand_b", "flow"),
        ];
        let names = |text: &str| -> Vec<String> {
            let found = matches(all.clone(), text);
            found.into_iter().map(|entry| entry.name).collect()
        };
        assert_eq!(names("tank"), ["tank_p", "Tank_T", "p_tank"]);
        assert_eq!(names("stand_b tank"), ["Tank_T"]);
        assert_eq!(names(" "), ["tank_p", "p_tank", "Tank_T", "flow"]);
        assert!(names("tank nothing").is_empty());
    }

    #[test]
    fn every_setting_is_found_by_name() {
        let state = AppState::default();
        for (text, name) in [
            ("theme", "light theme"),
            ("live mem", "Live memory"),
            ("welcome", "Welcome picture: "),
            ("shortcuts", "Keyboard shortcuts"),
        ] {
            let found = matches(entries(&state), text);
            let named = |entry: &Entry| entry.name.to_lowercase().contains(&name.to_lowercase());
            assert!(found.iter().any(named), "{text}: {found:?}");
        }
        let shown = state.welcome_picture().shown_in(state.color_scheme());
        let shown = Action::Apply(Intent::SetWelcomePicture(shown));
        assert!(entries(&state).iter().all(|entry| entry.action != shown));
    }

    #[test]
    fn with_nothing_open_only_what_works_is_found() {
        let state = AppState::default();
        let all = entries(&state);
        assert!(all.iter().any(|entry| entry.action == Action::Connect));
        assert!(!all.iter().any(|entry| matches!(
            entry.action,
            Action::View(_)
                | Action::Sources
                | Action::Run(Command::File(FileCommand::SaveWorkspace))
        )));
    }
}
