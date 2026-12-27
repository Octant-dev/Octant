//! # Application: Window
//!
//! Opens the window Octant runs in, and says what it draws with.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app/window.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`run`] | fn | reads the settings file ([`Store::open`]), creates the window titled "Octant", with the [`app_icon`](crate::app_icon), drawn with [`renderer`], and runs the app until it is closed, with the frame-time readout when [`RunOptions::frame_time`] asks |
//! | [`viewport_for`] | fn | the window for the remembered [`WindowSettings`]: at its rectangle, maximized by default or when it was, no smaller than [`theme::MIN_WINDOW_SIZE`], accepting dropped files |
//! | [`renderer`], [`RENDERER_VARIABLE`] | fn, const | OpenGL (`glow`), or wgpu when `OCTANT_RENDERER=wgpu`; why OpenGL is in the function's notes |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`OctantApp`]; [`settings`]; [`RunOptions`]; [`theme::MIN_WINDOW_SIZE`]; `eframe` |
//! | Used by | [`crate::run`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::OctantApp;
use crate::cli::RunOptions;
use crate::files::Files;
use crate::settings::{self, Store, WindowSettings};
use crate::theme;
use eframe::egui;

/// Native window title.
const WINDOW_TITLE: &str = "Octant";

/// The environment variable that picks the renderer: `wgpu` draws with wgpu;
/// unset, or anything else, with OpenGL (see [`renderer`]).
pub(crate) const RENDERER_VARIABLE: &str = "OCTANT_RENDERER";

/// The renderer the windows draw with: OpenGL (eframe's `glow`), unless
/// `choice` (the value of [`RENDERER_VARIABLE`]) is `wgpu`.
///
/// wgpu presents a window's frames through the flip model (DirectX or
/// Vulkan), which lets the graphics driver show them on a plane of their own,
/// apart from the desktop compositor's. On a laptop with two GPUs (Intel UHD
/// driving the screen, NVIDIA Quadro beside it), with the terminal popped out
/// into a second window, maximizing or minimizing any other window turned the
/// whole desktop black but for Octant's two windows, on every wgpu backend and
/// either GPU (2026-11-30). OpenGL presents through the compositor, and the
/// same steps left the desktop as it was. wgpu stays for diagnosis and is what
/// the headless tests draw with.
pub(crate) fn renderer(choice: Option<&str>) -> eframe::Renderer {
    if choice == Some("wgpu") {
        eframe::Renderer::Wgpu
    } else {
        eframe::Renderer::Glow
    }
}

/// Opens the native window and runs Octant until it is closed.
///
/// # Errors
///
/// Returns an error if the window or the graphics context cannot be created.
pub(crate) fn run(run_options: RunOptions) -> eframe::Result {
    // The settings are read before the window exists: its rectangle is part
    // of the window's creation.
    let (store, settings, notes) = Store::open(settings::default_path(), settings::ceiling_mib());
    let mut viewport = viewport_for(&settings.window);
    if let Some(icon) = crate::app_icon::icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: renderer(std::env::var(RENDERER_VARIABLE).ok().as_deref()),
        ..Default::default()
    };
    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |creation_context| {
            let context = &creation_context.egui_ctx;
            Ok(Box::new(
                OctantApp::new(context, Files::new())
                    .with_frame_time(run_options.frame_time)
                    .with_settings(context, store, settings, notes)
                    .with_files_to_open(run_options.files),
            ))
        }),
    )
}

/// Returns the window to open for the remembered `window`: at its rectangle
/// when one was saved, maximized when it was (and by default).
pub(crate) fn viewport_for(window: &WindowSettings) -> egui::ViewportBuilder {
    let mut viewport = egui::ViewportBuilder::default()
        .with_maximized(window.maximized)
        .with_min_inner_size(theme::MIN_WINDOW_SIZE)
        // The top bar is the title bar: see `regions::window_frame`.
        .with_decorations(false)
        .with_drag_and_drop(true);
    if let Some(rect) = window.rect {
        // Points of a window: far below what an `f32` holds exactly.
        #[allow(clippy::cast_possible_truncation)]
        let (x, y, width, height) = (
            rect.x as f32,
            rect.y as f32,
            rect.width as f32,
            rect.height as f32,
        );
        viewport = viewport
            .with_position(egui::pos2(x, y))
            .with_inner_size(egui::vec2(width, height));
    }
    viewport
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_draw_with_opengl_unless_wgpu_is_asked_for() {
        assert_eq!(renderer(None), eframe::Renderer::Glow);
        assert_eq!(renderer(Some("glow")), eframe::Renderer::Glow);
        assert_eq!(renderer(Some("anything")), eframe::Renderer::Glow);
        assert_eq!(renderer(Some("wgpu")), eframe::Renderer::Wgpu);
        assert_eq!(RENDERER_VARIABLE, "OCTANT_RENDERER");
    }
}
