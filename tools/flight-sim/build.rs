//! # Building the flight computers
//!
//! Compiles the C in `flight/computer` into two PC programs, so the simulator talks to them over pipes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/build.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::path::{Path, PathBuf};

/// The C files in `folder`, sorted.
fn sources(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "c"))
        .collect();
    found.sort();
    found
}

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("../../flight/computer");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    println!("cargo:rerun-if-changed={}", root.display());
    for name in ["rocket", "craft"] {
        let compiler = cc::Build::new()
            .include(root.join("common"))
            .include(root.join(name))
            .opt_level(2)
            .warnings(true)
            .get_compiler();
        let folder = out.join(name);
        let _ = std::fs::create_dir_all(&folder);
        let program = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let mut command = compiler.to_command();
        command.current_dir(&folder);
        for part in ["common", name, "host"] {
            command.args(sources(&root.join(part)));
        }
        if compiler.is_like_msvc() {
            command.arg(format!("/Fe:{}", program.display()));
        } else {
            command.arg("-o").arg(&program).arg("-lm");
        }
        match command.status() {
            Ok(status) if status.success() => {}
            other => panic!("the {name} flight computer did not compile: {other:?}"),
        }
        println!(
            "cargo:rustc-env={}_COMPUTER={}",
            name.to_uppercase(),
            program.display()
        );
    }
}
