//! # Names of Scroll Bars
//!
//! The bars of egui's scroll areas have no name of their own, so a screen reader
//! finds them without a word of what they scroll. This gives them one.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/scroll.rs` | UI widgets | Arturo de los Rios | 2026-12-27 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`name`] | fn | names the bars a scroll area shows |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `eframe::egui` |
//! | Used by | every scroll area of [`crate::ui::regions`] and [`crate::ui::views`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// Names the bars of the scroll area that was just shown after `what` it
/// scrolls. An area whose content fits has no bars and gets nothing.
pub(crate) fn name<R>(
    context: &egui::Context,
    shown: &egui::scroll_area::ScrollAreaOutput<R>,
    what: &str,
) {
    // egui's own ids: the area's with the number of the axis.
    for axis in 0..2_usize {
        let bar = shown.id.with(axis);
        if context.read_response(bar).is_some() {
            context.accesskit_node_builder(bar, |node| node.set_label(format!("Scroll {what}")));
        }
    }
}
