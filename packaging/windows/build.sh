#!/usr/bin/env bash
# Build Vesper for Windows. Run it in the MSYS2 "UCRT64" terminal
# (https://www.msys2.org), from the project folder:
#
#   packaging/windows/build.sh
#
# Result: dist/vesper/, a folder that runs on any Windows 10/11 PC
# (start bin\vesper.exe). To make an installer from it, open
# packaging/windows/vesper.iss in Inno Setup and press "Compile".
#
# The folder is laid out like MSYS2 itself, because GTK finds its files
# (icons, settings schemas, fonts setup, picture loaders) relative to its DLLs:
#   bin/          vesper.exe, all DLLs, data/ (our icons, fonts, engine data)
#   lib/          picture loaders (SVG, PNG, …)
#   share/        GTK settings schemas, Adwaita icons, fontconfig files
#   etc/fonts/    fontconfig setup (Vesper uses fontconfig for text, see fonts.rs)
set -euo pipefail

if [[ "${MSYSTEM:-}" != "UCRT64" ]]; then
    echo "Please run this in the MSYS2 UCRT64 terminal." >&2
    exit 1
fi

SRC="$(cd "$(dirname "$0")/../.." && pwd)"
DIST="$SRC/dist/vesper"
PREFIX=/ucrt64
PKG=mingw-w64-ucrt-x86_64

echo "== Installing build tools and GTK (only what's missing)"
pacman -S --needed --noconfirm \
    "$PKG-rust" "$PKG-gcc" "$PKG-pkgconf" \
    "$PKG-gtk4" "$PKG-libadwaita" "$PKG-librsvg" "$PKG-fontconfig"

echo "== Building"
cargo build --release --manifest-path "$SRC/Cargo.toml"

echo "== Collecting files in $DIST"
rm -rf "$DIST"
mkdir -p "$DIST/bin" "$DIST/lib" "$DIST/share/glib-2.0" "$DIST/share/icons" "$DIST/etc"

cp "$SRC/target/release/vesper.exe" "$DIST/bin/"
mkdir -p "$DIST/bin/data"
cp -r "$SRC/data/icons" "$SRC/data/fonts" "$DIST/bin/data/"
cp -r "$SRC/crates/rnote-engine/data" "$DIST/bin/data/engine"

# Picture loaders (GTK draws SVG icons with them).
cp -r "$PREFIX/lib/gdk-pixbuf-2.0" "$DIST/lib/"
# GTK's settings schemas (the file chooser needs them).
cp -r "$PREFIX/share/glib-2.0/schemas" "$DIST/share/glib-2.0/"
# Icon themes: Adwaita (window buttons, menus) and hicolor (the fallback).
cp -r "$PREFIX/share/icons/Adwaita" "$PREFIX/share/icons/hicolor" "$DIST/share/icons/"
# fontconfig's setup and rules.
cp -r "$PREFIX/etc/fonts" "$DIST/etc/"
cp -r "$PREFIX/share/fontconfig" "$DIST/share/" 2>/dev/null || true

# Every DLL that vesper.exe or a picture loader needs, from MSYS2.
copy_dlls() {
    ldd "$@" | awk '{print $3}' | grep -i "^$PREFIX/bin/" | sort -u |
        while read -r dll; do cp -u "$dll" "$DIST/bin/"; done
}
copy_dlls "$DIST/bin/vesper.exe"
copy_dlls "$DIST"/lib/gdk-pixbuf-2.0/2.10.0/loaders/*.dll
# GTK's Windows media and printing helpers are optional; skip them.

# The loaders list must point at the copied loaders, not at MSYS2.
GDK_PIXBUF_MODULEDIR="$DIST/lib/gdk-pixbuf-2.0/2.10.0/loaders" \
    gdk-pixbuf-query-loaders > "$DIST/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache"
# Make each path relative ("lib/gdk-pixbuf-2.0/…"), however it was written
# (C:/…, C:\…), so the folder can be moved anywhere.
sed -E -i 's#"[^"]*(lib[/\\]+gdk-pixbuf-2\.0)#"\1#' \
    "$DIST/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache"

cp "$SRC/LICENSE" "$DIST/"
echo "== Done: $DIST (run bin/vesper.exe)"
