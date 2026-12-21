// Imports
use crate::fileformats::{FileFormatLoader, rnoteformat};
use crate::store::{ChronoComponent, StrokeKey};
use crate::strokes::Stroke;
use crate::{Camera, Document};
use anyhow::Context;
use futures::channel::oneshot;
use serde::{Deserialize, Serialize};
use slotmap::{SecondaryMap, SlotMap};
use std::sync::Arc;
use tracing::error;

/// Trait for types which hold configuration needed for engine snapshots
pub trait Snapshotable {
    fn extract_snapshot_data(&self) -> Self;
}

// An engine snapshot, used when loading/saving the current document from/into a file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename = "engine_snapshot")]
pub struct EngineSnapshot {
    #[serde(rename = "document")]
    pub document: Document,
    #[serde(rename = "camera")]
    pub camera: Camera,
    #[serde(rename = "stroke_components")]
    pub stroke_components: Arc<SlotMap<StrokeKey, Arc<Stroke>>>,
    #[serde(rename = "chrono_components")]
    pub chrono_components: Arc<SecondaryMap<StrokeKey, Arc<ChronoComponent>>>,
    #[serde(rename = "chrono_counter")]
    pub chrono_counter: u32,
    /// Vesper: every stroke's outline (bounds, hitboxes; not saved in
    /// files) is already worked out, see [Self::prepare_geometry].
    #[serde(skip)]
    pub geometry_ready: bool,
}

impl Default for EngineSnapshot {
    fn default() -> Self {
        Self {
            document: Document::default(),
            camera: Camera::default(),
            stroke_components: Arc::new(SlotMap::with_key()),
            chrono_components: Arc::new(SecondaryMap::new()),
            chrono_counter: 0,
            geometry_ready: false,
        }
    }
}

impl EngineSnapshot {
    /// Vesper: work out every stroke's outline now, on all cores, so that
    /// [Engine::load_snapshot](crate::Engine::load_snapshot) doesn't have
    /// to. Call it on the background thread that read the file: it took
    /// ~35 ms of the window's time when opening a 2,000-stroke note.
    pub fn prepare_geometry(&mut self) {
        use crate::strokes::Content;
        use rayon::prelude::*;
        let strokes = Arc::make_mut(&mut self.stroke_components);
        strokes
            .values_mut()
            .collect::<Vec<_>>()
            .into_par_iter()
            .for_each(|stroke| Arc::make_mut(stroke).update_geometry());
        self.geometry_ready = true;
    }

    /// Loads a snapshot from the bytes of a .rnote file.
    ///
    /// To import this snapshot into the current engine, use [`Engine::load_snapshot()`].
    pub async fn load_from_rnote_bytes(bytes: Vec<u8>) -> anyhow::Result<Self> {
        let (snapshot_sender, snapshot_receiver) = oneshot::channel::<anyhow::Result<Self>>();

        rayon::spawn(move || {
            let result = || -> anyhow::Result<Self> {
                let rnote_file = rnoteformat::RnoteFile::load_from_bytes(&bytes)
                    .context("loading RnoteFile from bytes failed.")?;
                let mut snapshot: Self = ijson::from_value(&rnote_file.engine_snapshot)?;
                snapshot.prepare_geometry();
                Ok(snapshot)
            };

            if let Err(_data) = snapshot_sender.send(result()) {
                error!(
                    "Sending bytes result to receiver failed while loading rnote bytes in. Receiver already dropped."
                );
            }
        });

        snapshot_receiver.await?
    }
}
