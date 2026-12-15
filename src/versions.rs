//! Earlier versions of notes, and noticing notes changed elsewhere.
//!
//! **Earlier versions:** before a save replaces a note's file, Vesper keeps
//! a copy of the file as it was, at most one every `INTERVAL` while you work
//! (autosave runs every 30 s, so every save would be too many). The newest
//! `KEEP` copies per note are kept, in Vesper's own data folder, not next to
//! the note, so they are neither synced nor in the way:
//! `~/.local/share/vesper/versions/<note name>-<id>/<time>.rnote`
//! (Windows: `%LOCALAPPDATA%\vesper\versions\…`). `<time>` is when that
//! version was saved (milliseconds since 1970).
//!
//! **Changed elsewhere:** a note's file can be replaced while it is open,
//! e.g. by Syncthing or Nextcloud bringing your laptop's changes. A
//! `FileStamp` (time and size of the file) taken when Vesper read or wrote
//! it tells whether that happened.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// At most one kept version per this time.
pub const INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Versions kept per note.
pub const KEEP: usize = 30;

/// When and how big a file was, to notice when someone else replaced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    modified: SystemTime,
    len: u64,
}

impl FileStamp {
    /// The stamp of the file at `path` now (`None` if it doesn't exist).
    pub fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            modified: meta.modified().ok()?,
            len: meta.len(),
        })
    }

    /// When the file was last written.
    pub fn modified(&self) -> SystemTime {
        self.modified
    }
}

/// One kept version of a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub file: PathBuf,
    /// When this version was saved.
    pub saved: SystemTime,
}

/// The folder all versions live in.
pub fn root() -> PathBuf {
    crate::user_dirs(gtk4::glib::user_data_dir()).join("versions")
}

/// The folder for the versions of `note`: its name (to find it by hand)
/// plus a number made from its full path (two notes with the same name in
/// different folders stay apart).
fn folder(root: &Path, note: &Path) -> PathBuf {
    let name = note
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    root.join(format!(
        "{name}-{:016x}",
        fnv1a(note.as_os_str().as_encoded_bytes())
    ))
}

/// FNV-1a: a tiny hash that, unlike Rust's own, never changes between
/// Rust versions (the folder names must stay the same).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Versions are named by when they were saved, in milliseconds since 1970
/// (seconds are too coarse: two saves can happen within one second).
fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The kept versions of `note`, newest first.
pub fn list(root: &Path, note: &Path) -> Vec<Version> {
    let mut versions: Vec<Version> = std::fs::read_dir(folder(root, note))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let file = entry.path();
            let stem = file.file_stem()?.to_str()?;
            let saved = UNIX_EPOCH + Duration::from_millis(stem.parse().ok()?);
            (file.extension()? == "rnote").then_some(Version { file, saved })
        })
        .collect();
    versions.sort_by_key(|v| std::cmp::Reverse(v.saved));
    versions
}

/// Keep a copy of `note` as it is on disk now, unless the newest kept
/// version is less than `INTERVAL` older (`force`: keep it anyway, unless
/// it is already kept). Then remove the oldest beyond `KEEP`.
/// Returns whether a copy was made.
pub fn keep(root: &Path, note: &Path, force: bool) -> std::io::Result<bool> {
    let Some(stamp) = FileStamp::of(note) else {
        return Ok(false); // nothing to keep yet
    };
    let versions = list(root, note);
    let saved = millis(stamp.modified);
    if let Some(newest) = versions.first() {
        let newest = millis(newest.saved);
        let too_soon = u128::from(saved.saturating_sub(newest)) < INTERVAL.as_millis();
        if saved == newest || (too_soon && !force) {
            return Ok(false);
        }
    }
    let dir = folder(root, note);
    std::fs::create_dir_all(&dir)?;
    // Write under a temporary name first: a half-copied file must never
    // look like a version.
    let tmp = dir.join(format!("{saved}.rnote.part"));
    std::fs::copy(note, &tmp)?;
    std::fs::rename(&tmp, dir.join(format!("{saved}.rnote")))?;
    // A note of where these versions came from, for finding them by hand.
    let _ = std::fs::write(dir.join("note-path.txt"), note.to_string_lossy().as_bytes());

    for old in list(root, note).iter().skip(KEEP) {
        let _ = std::fs::remove_file(&old.file);
    }
    Ok(true)
}

/// Keep `bytes` as the version of `note` saved at `saved` (used when the
/// file on disk was already replaced, but the open note still has that
/// version). Same limit as `keep`.
pub fn keep_bytes(
    root: &Path,
    note: &Path,
    saved: SystemTime,
    bytes: &[u8],
) -> std::io::Result<()> {
    let saved = millis(saved);
    let dir = folder(root, note);
    let file = dir.join(format!("{saved}.rnote"));
    if file.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{saved}.rnote.part"));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, file)?;
    for old in list(root, note).iter().skip(KEEP) {
        let _ = std::fs::remove_file(&old.file);
    }
    Ok(())
}

/// Where to save your changes when the note was changed elsewhere:
/// "Name (my changes 2026-12-16 14-30).rnote" next to it, never an
/// existing file.
pub fn conflict_copy(note: &Path, when: &str) -> PathBuf {
    let dir = note.parent().unwrap_or(Path::new("."));
    let name = note
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".into());
    (1..)
        .map(|n| {
            let suffix = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            dir.join(format!("{name} (my changes {when}{suffix}).rnote"))
        })
        .find(|path| !path.exists())
        .expect("some name is free")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    /// Write `text` to `note` and pretend it was saved `minutes` after 0.
    fn save_note(note: &Path, text: &str, minutes: u64) {
        std::fs::write(note, text).unwrap();
        let time = UNIX_EPOCH + Duration::from_secs(1_800_000_000 + minutes * 60);
        File::options()
            .write(true)
            .open(note)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    #[test]
    fn versions_are_kept_every_ten_minutes_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("versions");
        let note = dir.path().join("Chem.rnote");
        assert!(!keep(&root, &note, false).unwrap(), "no file yet");

        save_note(&note, "first", 0);
        assert!(keep(&root, &note, false).unwrap());
        assert!(!keep(&root, &note, true).unwrap(), "already kept");

        save_note(&note, "autosave", 3);
        assert!(!keep(&root, &note, false).unwrap(), "too soon");
        assert!(keep(&root, &note, true).unwrap(), "forced");

        save_note(&note, "later", 15);
        assert!(keep(&root, &note, false).unwrap());

        let versions = list(&root, &note);
        let texts: Vec<String> = versions
            .iter()
            .map(|v| std::fs::read_to_string(&v.file).unwrap())
            .collect();
        assert_eq!(texts, ["later", "autosave", "first"]);
        assert!(versions[0].saved > versions[1].saved);
    }

    #[test]
    fn only_the_newest_versions_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("versions");
        let note = dir.path().join("Long.rnote");
        for i in 0..(KEEP as u64 + 5) {
            save_note(&note, &format!("v{i}"), i * 20);
            assert!(keep(&root, &note, false).unwrap());
        }
        let versions = list(&root, &note);
        assert_eq!(versions.len(), KEEP);
        let newest = std::fs::read_to_string(&versions[0].file).unwrap();
        assert_eq!(newest, format!("v{}", KEEP + 4));
    }

    #[test]
    fn notes_with_the_same_name_keep_separate_versions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("versions");
        std::fs::create_dir_all(dir.path().join("a")).unwrap();
        std::fs::create_dir_all(dir.path().join("b")).unwrap();
        let (a, b) = (dir.path().join("a/N.rnote"), dir.path().join("b/N.rnote"));
        save_note(&a, "a", 0);
        save_note(&b, "b", 0);
        keep(&root, &a, false).unwrap();
        keep(&root, &b, false).unwrap();
        assert_eq!(list(&root, &a).len(), 1);
        assert_eq!(
            std::fs::read_to_string(&list(&root, &b)[0].file).unwrap(),
            "b"
        );
        // The folder name never changes between Vesper versions.
        assert_eq!(fnv1a(b"inkpad"), 0xffbc_73c9_39ea_7bc0);
    }

    #[test]
    fn stamps_notice_a_replaced_file() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("Sync.rnote");
        assert_eq!(FileStamp::of(&note), None);
        save_note(&note, "mine", 0);
        let known = FileStamp::of(&note);
        assert_eq!(FileStamp::of(&note), known);
        save_note(&note, "from laptop", 5);
        assert_ne!(FileStamp::of(&note), known);
    }

    #[test]
    fn conflict_copies_never_replace_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("Chem.rnote");
        let first = conflict_copy(&note, "2026-12-16 14-30");
        assert_eq!(
            first.file_name().unwrap(),
            "Chem (my changes 2026-12-16 14-30).rnote"
        );
        std::fs::write(&first, "x").unwrap();
        let second = conflict_copy(&note, "2026-12-16 14-30");
        assert_eq!(
            second.file_name().unwrap(),
            "Chem (my changes 2026-12-16 14-30 2).rnote"
        );
    }
}
