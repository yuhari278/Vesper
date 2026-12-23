//! The functions `NativeNote.kt` declares as `external`. Java finds them by
//! their long names: `Java_<package>_<class>_<function>`.
//!
//! Kotlin holds a note as a number, the address of a `Mutex<Note>`. It must
//! give back a note exactly once (`close`) and not use it afterwards;
//! `NativeNote.kt` takes care of that.
//!
//! Errors and panics become Java exceptions here: a panic must never cross
//! into Java (that would end the app without a word).

use crate::note::{Action, Note, PenPoint, Region, Tool};
use anyhow::{Context, anyhow, bail};
use jni::JNIEnv;
use jni::objects::{JByteArray, JByteBuffer, JClass, JIntArray, JString};
use jni::sys::{jboolean, jbyteArray, jdouble, jint, jintArray, jlong};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::{Mutex, PoisonError};
use vesper_engine::fonts;

/// Run `work`; if it fails, throw a Java exception and return `failed`.
fn run<T>(env: &mut JNIEnv, failed: T, work: impl FnOnce(&mut JNIEnv) -> anyhow::Result<T>) -> T {
    let result = catch_unwind(AssertUnwindSafe(|| work(env))).unwrap_or_else(|panic| {
        let text = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("no details");
        Err(anyhow!("Vesper's engine stopped: {text}"))
    });
    result.unwrap_or_else(|e| {
        // An exception that is already on its way must not be replaced.
        if !env.exception_check().unwrap_or(false) {
            let _ = env.throw_new("java/lang/RuntimeException", format!("{e:#}"));
        }
        failed
    })
}

/// Run `work` on the note behind the number `note`.
fn with_note<T>(
    note: jlong,
    work: impl FnOnce(&mut Note) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let note = note as *const Mutex<Note>;
    if note.is_null() {
        bail!("the note is closed");
    }
    // SAFETY: the number came from `hand_over` and `close` has not been
    // called with it yet (NativeNote.kt).
    let note = unsafe { &*note };
    // After a panic the note is still usable enough to save it.
    work(&mut note.lock().unwrap_or_else(PoisonError::into_inner))
}

fn hand_over(note: Note) -> jlong {
    Box::into_raw(Box::new(Mutex::new(note))) as jlong
}

/// A region as Kotlin gets it: [x, y, width, height], or null for nothing.
fn region_array(env: &mut JNIEnv, region: Option<Region>) -> anyhow::Result<jintArray> {
    let Some(r) = region else {
        return Ok(ptr::null_mut());
    };
    let array: JIntArray = env.new_int_array(4)?;
    env.set_int_array_region(&array, 0, &[r.x, r.y, r.width, r.height])?;
    Ok(array.into_raw())
}

macro_rules! name {
    ($(#[$doc:meta])* fn $name:ident($env:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $failed:expr, $body:expr) => {
        $(#[$doc])*
        #[unsafe(no_mangle)]
        pub extern "system" fn $name<'l>(
            mut env: JNIEnv<'l>,
            _class: JClass<'l>
            $(, $arg: $ty)*
        ) -> $ret {
            run(&mut env, $failed, |$env| $body)
        }
    };
}

name!(
    /// Draw text with the fonts in this folder. Before any note with text.
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeUseFonts(env, folder: JString<'l>) -> (), (),
    {
        // Only once: a second time would list every font twice.
        static DONE: Mutex<bool> = Mutex::new(false);
        let mut done = DONE.lock().unwrap_or_else(PoisonError::into_inner);
        if !*done {
            let folder: String = env.get_string(&folder)?.into();
            if !fonts::register(folder.as_ref()) || !fonts::pin_serif(fonts::RNOTE_SERIF_DEFAULT) {
                bail!("the fonts in {folder} can't be used");
            }
            *done = true;
        }
        Ok(())
    }
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeNew(_env) -> jlong, 0,
    Ok(hand_over(Note::new()?))
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeOpen(env, bytes: JByteArray<'l>) -> jlong, 0,
    Ok(hand_over(Note::open(&env.convert_byte_array(&bytes)?)?))
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeSave(env, note: jlong) -> jbyteArray, ptr::null_mut(),
    {
        let bytes = with_note(note, |n| n.save())?;
        Ok(env.byte_array_from_slice(&bytes)?.into_raw())
    }
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeClose(_env, note: jlong) -> (), (),
    {
        let note = note as *mut Mutex<Note>;
        if !note.is_null() {
            // SAFETY: made by `hand_over`; NativeNote.kt closes a note once.
            drop(unsafe { Box::from_raw(note) });
        }
        Ok(())
    }
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeSetSize(_env, note: jlong, width: jint, height: jint) -> (), (),
    with_note(note, |n| { n.set_size(width, height); Ok(()) })
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeFitWidth(_env, note: jlong) -> (), (),
    with_note(note, |n| { n.fit_width(); Ok(()) })
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeScroll(_env, note: jlong, dx: jdouble, dy: jdouble) -> (), (),
    with_note(note, |n| { n.scroll(dx, dy); Ok(()) })
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeZoom(_env, note: jlong, factor: jdouble, x: jdouble, y: jdouble) -> (), (),
    with_note(note, |n| { n.zoom(factor, x, y); Ok(()) })
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeZoomDone(_env, note: jlong) -> (), (),
    with_note(note, |n| { n.zoom_done(); Ok(()) })
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeSetTool(_env, note: jlong, tool: jint) -> (), (),
    with_note(note, |n| { n.set_tool(Tool::from_number(tool)?); Ok(()) })
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeSetToolLook(_env, note: jlong, tool: jint, argb: jint, width: jdouble) -> (), (),
    with_note(note, |n| { n.set_tool_look(Tool::from_number(tool)?, argb as u32, width); Ok(()) })
);

name!(
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativePen(
        env, note: jlong, action: jint, x: jdouble, y: jdouble, pressure: jdouble, time_ms: jlong, eraser_end: jboolean
    ) -> jintArray, ptr::null_mut(),
    {
        let action = Action::from_number(action)?;
        let point = PenPoint { x, y, pressure, time_ms };
        let region = with_note(note, |n| Ok(n.pen(action, point, eraser_end != 0)))?;
        region_array(env, region)
    }
);

name!(
    /// Undo (or redo).
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeUndo(_env, note: jlong, redo: jboolean) -> (), (),
    with_note(note, |n| { if redo != 0 { n.redo() } else { n.undo() }; Ok(()) })
);

name!(
    /// Bits: 1 = can undo, 2 = can redo.
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeCanUndo(_env, note: jlong) -> jint, 0,
    with_note(note, |n| Ok(i32::from(n.can_undo()) | i32::from(n.can_redo()) << 1))
);

name!(
    /// Bits: 1 = draw the view again, 2 = more is being drawn, ask again.
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeUpdate(_env, note: jlong) -> jint, 0,
    with_note(note, |n| {
        let (redraw, more) = n.update();
        Ok(i32::from(redraw) | i32::from(more) << 1)
    })
);

name!(
    /// Draw a region into a direct buffer of RGBA pixels.
    fn Java_io_github_yuhari278_vesper_engine_NativeNote_nativeDraw(
        env, note: jlong, x: jint, y: jint, width: jint, height: jint, pixels: JByteBuffer<'l>
    ) -> (), (),
    {
        let start = env.get_direct_buffer_address(&pixels).context("not a direct buffer")?;
        let len = env.get_direct_buffer_capacity(&pixels)?;
        // SAFETY: Java keeps the buffer while this function runs, and
        // NativeNote.kt lets only one thread at a time use it.
        let pixels = unsafe { std::slice::from_raw_parts_mut(start, len) };
        with_note(note, |n| n.draw(Region { x, y, width, height }, pixels))
    }
);
