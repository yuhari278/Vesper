//! Vesper's note files (`.vspr`).
//!
//! A `.vspr` file is a zip archive (any unzip tool can open it):
//!
//! ```text
//! mimetype        "application/x-vesper-note" (first and uncompressed,
//!                 so programs can tell what the file is)
//! note.json       the note: page setup and every stroke, shape and text
//!                 box (layout in schema.rs, explained in docs/vspr-format.md)
//! images/1.svg    SVG drawings, e.g. imported PDF pages
//! images/2.png    pictures
//! ```
//!
//! The layout belongs to Vesper, not to the engine (`convert.rs` translates
//! between the two), and has a version number, so notes keep opening when
//! the engine changes. `.rnote` files from Rnote can still be imported.

mod convert;
pub mod schema;

use anyhow::{Context, anyhow, bail};
use gtk4::gio;
use serde::Deserialize;
use std::io::{Cursor, Read, Write};
use vesper_engine::engine::EngineSnapshot;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// File name extension of Vesper notes.
pub const EXTENSION: &str = "vspr";
/// What the `mimetype` file in the zip says (and the desktop's file type).
pub const MIME_TYPE: &str = "application/x-vesper-note";

/// The note in `snapshot` as the bytes of a `.vspr` file.
pub fn to_bytes(snapshot: &EngineSnapshot) -> anyhow::Result<Vec<u8>> {
    let (note, files) = convert::to_note(snapshot)?;
    let json = serde_json::to_vec(&note)?;

    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    // Level 3: nearly as small as the default, much quicker (autosave).
    let deflated = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(3));
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("mimetype", stored)?;
    zip.write_all(MIME_TYPE.as_bytes())?;
    zip.start_file("note.json", deflated)?;
    zip.write_all(&json)?;
    for file in files {
        let options = if file.compressed { stored } else { deflated };
        // Big files (> 4 GB) need the zip64 extension.
        let options = options.large_file(file.bytes.len() as u64 >= u32::MAX as u64);
        zip.start_file(file.name, options)?;
        zip.write_all(&file.bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Read the bytes of a `.vspr` file.
pub fn from_bytes(bytes: &[u8]) -> anyhow::Result<EngineSnapshot> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).context("it is not a Vesper note")?;
    let json = read_file(&mut zip, "note.json").context("it is not a Vesper note")?;

    // Look at the version first: a newer layout may not parse as this one.
    #[derive(Deserialize)]
    struct Head {
        format: String,
        version: u32,
    }
    let head: Head = serde_json::from_slice(&json).context("its note.json is damaged")?;
    if head.format != schema::FORMAT {
        bail!("it is not a Vesper note");
    }
    if head.version > schema::VERSION {
        bail!(
            "it was saved by a newer version of Vesper (note format {}). Update Vesper to open it",
            head.version
        );
    }
    // Upgrades from older versions go here once there are any, e.g.
    // `if head.version == 1 { json = upgrade_1_to_2(json)? }`.
    let note: schema::Note = serde_json::from_slice(&json).context("its note.json is damaged")?;
    let mut snapshot = convert::from_note(&note, |name| read_file(&mut zip, name))?;
    // Here (usually a background thread), not when the window shows it.
    snapshot.prepare_geometry();
    Ok(snapshot)
}

fn read_file(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> anyhow::Result<Vec<u8>> {
    let mut file = zip
        .by_name(name)
        .with_context(|| format!("{name} is missing in the note"))?;
    let mut bytes = Vec::with_capacity(file.size().min(1 << 30) as usize);
    file.read_to_end(&mut bytes)
        .with_context(|| format!("{name} in the note is damaged"))?;
    Ok(bytes)
}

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
