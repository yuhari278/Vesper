//! Vesper: which fonts text is drawn with. Used by the desktop app and the
//! Android app, so a note's text has the same size in both.

use std::path::Path;

/// Make the fonts in `dir` usable by the app (only by the app, nothing is
/// installed). Must run before any text is drawn: each thread reads the
/// font list once, when it first draws text.
pub fn register(dir: &Path) -> bool {
    // fontconfig decides which font files Pango (and so GTK and the engine)
    // can use. It comes with GTK on Linux, with the MSYS2 GTK on Windows
    // (where main.rs makes Pango use it instead of Windows' own font
    // system), and inside our library on Android. So text is laid out the
    // same way everywhere.
    #[link(name = "fontconfig")]
    unsafe extern "C" {
        fn FcConfigAppFontAddDir(
            config: *mut std::ffi::c_void,
            dir: *const std::ffi::c_char,
        ) -> std::ffi::c_int;
    }
    // fontconfig takes the folder as bytes: the file system's own on
    // Linux, UTF-8 on Windows.
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        dir.as_os_str().as_bytes()
    };
    #[cfg(not(unix))]
    let Some(bytes) = dir.to_str().map(str::as_bytes) else {
        return false;
    };
    let Ok(dir) = std::ffi::CString::new(bytes) else {
        return false;
    };
    // SAFETY: a null config means "the current configuration", and `dir`
    // is a valid C string that lives for the whole call.
    unsafe { FcConfigAppFontAddDir(std::ptr::null_mut(), dir.as_ptr()) != 0 }
}

/// Rnote's default text font is the generic name "serif", which every
/// computer maps to some font of its own (Noto Serif, DejaVu Serif,
/// Liberation Serif, …). Text then wraps differently and handwriting next to
/// it no longer lines up. Vesper always draws "serif" with one font: the one
/// the notes were written with. Liberation Serif (bundled, Times New Roman
/// sizes) matches the user's Rnote notes.
pub const RNOTE_SERIF_DEFAULT: &str = "Liberation Serif";

/// Draw the generic "serif" with `family` ("" = leave it to the computer).
/// Like `register`, before any text is drawn.
pub fn pin_serif(family: &str) -> bool {
    if family.is_empty() {
        return true;
    }
    #[link(name = "fontconfig")]
    unsafe extern "C" {
        fn FcConfigParseAndLoadFromMemory(
            config: *mut std::ffi::c_void,
            buffer: *const std::ffi::c_char,
            complain: std::ffi::c_int,
        ) -> std::ffi::c_int;
        fn FcConfigGetCurrent() -> *mut std::ffi::c_void;
    }
    // A "strong" alias wins over the computer's own (weak) preferences, but
    // not over a font a text box names itself.
    let escaped = family
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let xml = format!(
        "<?xml version=\"1.0\"?><fontconfig><alias binding=\"strong\">\
         <family>serif</family><prefer><family>{escaped}</family></prefer>\
         </alias></fontconfig>"
    );
    let Ok(xml) = std::ffi::CString::new(xml) else {
        return false;
    };
    // SAFETY: unlike most fontconfig functions this one needs a real
    // config (null crashes): the current one, which fontconfig keeps alive.
    // `xml` lives for the whole call.
    unsafe {
        let config = FcConfigGetCurrent();
        !config.is_null() && FcConfigParseAndLoadFromMemory(config, xml.as_ptr(), 1) != 0
    }
}
