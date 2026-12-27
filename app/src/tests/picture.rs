//! # Picture Tests
//!
//! A plot exported as a picture through the window: the panel menu, the file
//! that is written, and what is and is not in it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/picture.rs` | Tests | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! None: tests only.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the helpers of `app/src/tests/mod.rs`; [`crate::files`] (a picker that answers a path); [`crate::picture`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::files::Files;
use crate::requests::FileCommand;
use crate::state::Intent;
use crate::tests::Folder;
use crate::ui::dock::tabs::{EXPORT_PICTURE_LABEL, MENU_LABEL};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use std::path::{Path, PathBuf};

/// A window with the bench run in one plot, whose picture dialog answers
/// `path`.
fn drawing_to(path: PathBuf) -> Harness<'static, OctantApp> {
    let mut harness = headless_with_files(move || {
        Files::with_picker(Box::new(|_| None))
            .with_picture_picker(Box::new(move |_, _| Some(path.clone())))
    });
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
}

/// Asks for the picture of the active view and waits for the notice of it.
fn export(harness: &mut Harness<'_, OctantApp>) {
    let context = harness.ctx.clone();
    let view = harness.state().state.views().active().id;
    harness
        .state_mut()
        .run_files(FileCommand::ExportPicture(view), &context);
    wait_for_the_picture(harness);
}

/// Steps frames until the picture's notice is shown.
fn wait_for_the_picture(harness: &mut Harness<'_, OctantApp>) {
    step_until(harness, "the picture to be written", |app| {
        app.state
            .notices()
            .iter()
            .any(|notice| notice.text.contains("the plot") || notice.text.contains("The plot"))
    });
}

/// Returns the size and the pixels of the PNG at `path`.
fn pixels(path: &Path) -> (u32, u32, Vec<u8>) {
    let image = eframe::icon_data::from_png_bytes(&std::fs::read(path).unwrap()).unwrap();
    (image.width, image.height, image.rgba)
}

#[test]
fn the_panel_menu_exports_the_plot_as_a_png() {
    let folder = Folder::new("picture-menu");
    let out = folder.0.join("plot.png");
    let mut harness = drawing_to(out.clone());
    harness.get_all_by_label(MENU_LABEL).next().unwrap().click();
    harness.run();
    harness.get_by_label(EXPORT_PICTURE_LABEL).click();
    wait_for_the_picture(&mut harness);
    let (width, height, rgba) = pixels(&out);
    assert!(width > 400 && height > 200, "{width}x{height}");
    let mut colors: Vec<&[u8; 4]> = rgba.as_chunks::<4>().0.iter().collect();
    colors.sort_unstable();
    colors.dedup();
    assert!(colors.len() > 20, "only {} colors", colors.len());
    let text = &harness.state().state.notices().last().unwrap().text;
    assert!(text.starts_with("Exported the plot to"), "{text}");
}

#[test]
fn an_svg_holds_the_traces_in_their_colors_and_no_font() {
    let folder = Folder::new("picture-svg");
    let out = folder.0.join("plot.svg");
    let mut harness = drawing_to(out.clone());
    export(&mut harness);
    let svg = std::fs::read_to_string(&out).unwrap();
    assert!(svg.starts_with("<svg "), "{}", &svg[..60]);
    assert!(svg.trim_end().ends_with("</svg>"));
    assert_eq!(svg.matches("<g ").count(), svg.matches("</g>").count());
    assert!(!svg.contains("<text") && !svg.contains("NaN") && !svg.contains("inf"));
    let state = &harness.state().state;
    let palette = crate::theme::active_palette(&harness.ctx);
    let crate::state::views::ViewKind::Plot(plot) = &state.views().active().kind else {
        panic!("the active view is a plot");
    };
    assert!(!plot.channels.is_empty());
    for id in &plot.channels {
        let [red, green, blue, _] = palette.channel(state.display(id).unwrap()).to_array();
        let color = format!("#{red:02x}{green:02x}{blue:02x}");
        assert!(svg.contains(&color), "{} in {color}", id.as_str());
    }
}

#[test]
fn a_picture_shows_neither_the_pointer_nor_what_it_hovers() {
    let folder = Folder::new("picture-hover");
    let out = folder.0.join("plot.svg");
    let mut harness = drawing_to(out.clone());
    export(&mut harness);
    let without = std::fs::read_to_string(&out).unwrap();
    std::fs::remove_file(&out).unwrap();
    let texts: Vec<_> = harness
        .state()
        .state
        .notices()
        .iter()
        .map(|n| n.id)
        .collect();
    for id in texts {
        harness.state_mut().state.apply(Intent::DismissNotice(id));
    }
    let plot = harness
        .get_all_by_label(crate::ui::views::plot::PLOT_LABEL)
        .next()
        .unwrap()
        .rect();
    harness.hover_at(plot.center());
    harness.run();
    export(&mut harness);
    let hovered = std::fs::read_to_string(&out).unwrap();
    assert!(without == hovered, "the hover is in the picture");
}

#[test]
fn a_name_without_a_picture_extension_gets_png() {
    let folder = Folder::new("picture-name");
    let mut harness = drawing_to(folder.0.join("run.2"));
    export(&mut harness);
    let (width, _, _) = pixels(&folder.0.join("run.2.png"));
    assert!(width > 400);
}

#[test]
fn a_picture_that_cannot_be_written_is_a_notice() {
    let folder = Folder::new("picture-refused");
    let mut harness = drawing_to(folder.0.join("no such folder").join("plot.png"));
    export(&mut harness);
    let text = &harness.state().state.notices().last().unwrap().text;
    assert!(text.starts_with("The plot was not exported to"), "{text}");
}

#[test]
#[ignore = "writes the pictures of one plot to OCTANT_PICTURE_FOLDER, to look at"]
fn pictures_to_look_at() {
    let folder = PathBuf::from(std::env::var("OCTANT_PICTURE_FOLDER").unwrap());
    for name in ["plot.png", "plot.svg"] {
        let mut harness = drawing_to(folder.join(name));
        export(&mut harness);
    }
    let mut harness = headless_with_files({
        let out = folder.join("lanes.png");
        move || {
            Files::with_picker(Box::new(|_| None))
                .with_picture_picker(Box::new(move |_, _| Some(out.clone())))
        }
    });
    drop_files(&mut harness, vec![fixture("bench_run.csv")]);
    wait_for_loads(&mut harness);
    export(&mut harness);
}

/// Writes a noisy sine of 40,000 rows with a gap in the middle to `folder`.
fn dense_file(folder: &Path) -> PathBuf {
    use std::fmt::Write as _;
    let mut text = String::from("time,value\n");
    for row in (0..40_000_u32).filter(|row| !(18_000..22_000).contains(row)) {
        let time = f64::from(row) / 1_000.0;
        let noise = f64::from(row * 7_919 % 101) / 200.0;
        let _ = writeln!(text, "{time},{}", (time / 3.0).sin() + noise);
    }
    let path = folder.join("dense.csv");
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn a_dense_trace_is_one_outline_on_each_side_of_a_gap() {
    let folder = Folder::new("picture-dense");
    let out = folder.0.join("plot.svg");
    let dense = dense_file(&folder.0);
    let mut harness = headless_with_files({
        let out = out.clone();
        move || {
            Files::with_picker(Box::new(|_| None))
                .with_picture_picker(Box::new(move |_, _| Some(out.clone())))
        }
    });
    open_in_one_plot(&mut harness, vec![dense]);
    export(&mut harness);
    let svg = std::fs::read_to_string(&out).unwrap();
    let long = svg.lines().filter(|line| line.matches('L').count() > 200);
    assert_eq!(long.count(), 2, "one outline a stretch");
    if let Ok(folder) = std::env::var("OCTANT_PICTURE_FOLDER") {
        std::fs::copy(&out, Path::new(&folder).join("dense.svg")).unwrap();
    }
}
