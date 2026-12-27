//! # Build Script
//!
//! Embeds the app icon (`app/assets/app-icon/octant-app-icon.ico`) into the
//! Windows executable, so Explorer, the taskbar and shortcuts show it, and the
//! manifest (`app/assets/windows/octant.manifest`), which says why it chooses
//! the heap that keeps frames short while the live store fills. Other
//! targets build nothing here; the window icon itself comes from
//! `app/src/app_icon.rs` on every platform.
//!
//! If the Windows resource compiler cannot be found, the build goes on with a
//! warning and the executable keeps the default icon and heap.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// The resource script naming the icon and the manifest, relative to `app/`.
const RESOURCE: &str = "assets/app-icon/octant.rc";

fn main() {
    println!("cargo::rerun-if-changed={RESOURCE}");
    println!("cargo::rerun-if-changed=assets/app-icon/octant-app-icon.ico");
    println!("cargo::rerun-if-changed=assets/windows/octant.manifest");
    if let Err(error) = embed_resource::compile(RESOURCE, embed_resource::NONE).manifest_optional()
    {
        println!("cargo::warning=the app icon and the manifest were not embedded in the executable: {error}");
    }
}
