//! Vesper's engine for the Android app (`android/`).
//!
//! - `note.rs`: one open note (open, save, write, draw). Plain Rust.
//! - `java.rs`: the functions Kotlin calls (`NativeNote.kt`), through JNI,
//!   Java's way of calling other languages.
//!
//! It is the same engine as the desktop app's, built without GTK.

extern crate nalgebra as na;
extern crate parry2d_f64 as p2d;

mod java;
pub mod note;
