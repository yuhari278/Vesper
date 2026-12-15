#!/usr/bin/env bash
# Install Vesper for your user only (no root needed):
#   packaging/linux/install.sh            build and install into ~/.local
#   packaging/linux/install.sh --remove   uninstall
# PREFIX=/some/dir installs somewhere else.
#
# Layout (the program finds its data in data/ next to itself):
#   $PREFIX/lib/vesper/vesper            the program
#   $PREFIX/lib/vesper/data/             icons, fonts, engine data
#   $PREFIX/bin/vesper                   link to the program
#   $PREFIX/share/applications/…desktop  menu entry
#   $PREFIX/share/icons/hicolor/…        app icon
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
SRC="$(cd "$(dirname "$0")/../.." && pwd)"
APP_ID=io.github.yuhari278.Vesper
APP_DIR="$PREFIX/lib/vesper"

remove() {
    rm -rf "$APP_DIR"
    rm -f "$PREFIX/bin/vesper" \
        "$PREFIX/share/applications/$APP_ID.desktop" \
        "$PREFIX/share/icons/hicolor/scalable/apps/$APP_ID.svg"
}

if [[ "${1:-}" == "--remove" ]]; then
    remove
    echo "Vesper removed from $PREFIX"
    exit 0
fi

if [[ "${SKIP_BUILD:-}" != 1 ]]; then
    cargo build --release --manifest-path "$SRC/Cargo.toml"
fi

remove
mkdir -p "$APP_DIR/data" "$PREFIX/bin" "$PREFIX/share/applications" \
    "$PREFIX/share/icons/hicolor/scalable/apps"
install -m 755 "$SRC/target/release/vesper" "$APP_DIR/vesper"
cp -r "$SRC/data/icons" "$SRC/data/fonts" "$APP_DIR/data/"
cp -r "$SRC/crates/rnote-engine/data" "$APP_DIR/data/engine"
ln -s "$APP_DIR/vesper" "$PREFIX/bin/vesper"
install -m 644 "$SRC/packaging/linux/$APP_ID.desktop" "$PREFIX/share/applications/"
install -m 644 "$SRC/data/icons/hicolor/scalable/apps/$APP_ID.svg" \
    "$PREFIX/share/icons/hicolor/scalable/apps/"
# Let the desktop notice the new menu entry and icon (if the tools exist).
update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true

echo "Vesper installed in $APP_DIR (run: vesper)"
