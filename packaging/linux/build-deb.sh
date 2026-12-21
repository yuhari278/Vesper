#!/usr/bin/env bash
# Build a .deb package of Vesper (Ubuntu / Debian):
#   packaging/linux/build-deb.sh        → dist/vesper_<version>_<arch>.deb
# Install it with:  sudo apt install ./dist/vesper_<version>_<arch>.deb
#
# Same layout as install.sh, under /usr:
#   /usr/lib/vesper/vesper, /usr/lib/vesper/data/   the program and its data
#   /usr/bin/vesper                                  link to the program
#   /usr/share/applications, icons, mime/packages    menu entry, icon, .vspr type
# The package's dependencies are worked out from the libraries the program
# uses (dpkg-shlibdeps), so it needs a system at least as new as the one it
# was built on.
set -euo pipefail

SRC="$(cd "$(dirname "$0")/../.." && pwd)"
APP_ID=io.github.yuhari278.Vesper
VERSION="$(cargo metadata --manifest-path "$SRC/Cargo.toml" --no-deps --format-version 1 \
    | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="vesper"))')"
ARCH="$(dpkg --print-architecture)"
OUT="$SRC/dist"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
ROOT="$WORK/root"

if [[ "${SKIP_BUILD:-}" != 1 ]]; then
    cargo build --release --manifest-path "$SRC/Cargo.toml"
fi

mkdir -p "$ROOT/DEBIAN" "$ROOT/usr/lib/vesper/data" "$ROOT/usr/bin" \
    "$ROOT/usr/share/applications" "$ROOT/usr/share/icons/hicolor/scalable/apps" \
    "$ROOT/usr/share/mime/packages" "$ROOT/usr/share/doc/vesper"
install -m 755 "${CARGO_TARGET_DIR:-$SRC/target}/release/vesper" "$ROOT/usr/lib/vesper/vesper"
# Keep the function names (only debug info goes): a crash report
# (`coredumpctl info`) then says where in Vesper it happened.
strip --strip-debug "$ROOT/usr/lib/vesper/vesper"
cp -r "$SRC/data/icons" "$SRC/data/fonts" "$SRC/data/themes" "$ROOT/usr/lib/vesper/data/"
ln -s ../lib/vesper/vesper "$ROOT/usr/bin/vesper"
install -m 644 "$SRC/packaging/linux/$APP_ID.desktop" "$ROOT/usr/share/applications/"
install -m 644 "$SRC/data/icons/hicolor/scalable/apps/$APP_ID.svg" \
    "$ROOT/usr/share/icons/hicolor/scalable/apps/"
install -m 644 "$SRC/packaging/linux/$APP_ID.xml" "$ROOT/usr/share/mime/packages/"
install -m 644 "$SRC/LICENSE" "$ROOT/usr/share/doc/vesper/copyright"
find "$ROOT/usr/lib/vesper/data" -type f -exec chmod 644 {} +
find "$ROOT" -type d -exec chmod 755 {} +

# Dependencies from the linked libraries (dpkg-shlibdeps wants a debian/
# folder to run in).
mkdir -p "$WORK/debian"
echo "Source: vesper" > "$WORK/debian/control"
DEPENDS="$(cd "$WORK" && dpkg-shlibdeps -O "root/usr/lib/vesper/vesper" 2>/dev/null \
    | sed -n 's/^shlibs:Depends=//p')"

cat > "$ROOT/DEBIAN/control" <<EOF
Package: vesper
Version: $VERSION
Architecture: $ARCH
Maintainer: Yuhari <noreply@github.com>
Section: graphics
Priority: optional
Depends: $DEPENDS
Installed-Size: $(du -sk "$ROOT/usr" | cut -f1)
Homepage: https://github.com/yuhari278/Vesper
Description: pen-first handwritten notes and PDF annotation
 Vesper is a note app made for writing with a pen or tablet: pressure
 sensitive ink, fixed pages or an endless canvas, PDF import with a
 OneNote-style highlighter that snaps to the PDF's text, shapes, text
 boxes, and export to PDF and pictures. Notes are .vspr files; Rnote
 notes can be imported.
EOF

mkdir -p "$OUT"
DEB="$OUT/vesper_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$ROOT" "$DEB" >/dev/null
echo "Built $DEB"
