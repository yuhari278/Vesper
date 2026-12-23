//! Vesper's note files (`.vspr`) in the desktop app: the format itself is
//! in `crates/vesper-notefile` (shared with the Android app); here it runs
//! on background threads, next to importing Rnote's `.rnote` files.

pub use vesper_notefile::{EXTENSION, from_bytes, to_bytes};

use anyhow::{Context, anyhow};
use gtk4::gio;
use vesper_engine::engine::EngineSnapshot;

/// [`to_bytes`] on a background thread, so the window stays responsive.
pub async fn encode(snapshot: EngineSnapshot) -> anyhow::Result<Vec<u8>> {
    gio::spawn_blocking(move || to_bytes(&snapshot))
        .await
        .map_err(|_| anyhow!("saving stopped unexpectedly"))?
}

/// [`from_bytes`] on a background thread.
pub async fn decode(bytes: Vec<u8>) -> anyhow::Result<EngineSnapshot> {
    gio::spawn_blocking(move || from_bytes(&bytes))
        .await
        .map_err(|_| anyhow!("opening stopped unexpectedly"))?
}

/// Read a note from Rnote (`.rnote`), for "Import Rnote Note".
pub async fn import_rnote(bytes: Vec<u8>) -> anyhow::Result<EngineSnapshot> {
    EngineSnapshot::load_from_rnote_bytes(bytes)
        .await
        .context("it is damaged or not an Rnote note")
}

/// Whether `path` is an Rnote note (to import) rather than a Vesper note.
pub fn is_rnote(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rnote"))
}

#[cfg(test)]
mod tests;
