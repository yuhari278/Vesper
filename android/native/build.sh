#!/usr/bin/env bash
# Build Vesper's Rust engine for Android phones (64-bit ARM) and put it in
# the app: app/src/main/jniLibs/arm64-v8a/libvesper_android.so
#
#   android/native/build.sh          everything that isn't built yet
#   android/native/build.sh cairo    build this library again, then the rest
#
# Needs: the Android NDK (version below), Rust with the target
# aarch64-linux-android, cmake, pkg-config, glib's tools (libglib2.0-dev-bin)
# and python3-venv. Downloads about 70 MB of C libraries (sources.txt), once.
# Everything is made in target/android; delete that folder to start over.
set -euo pipefail

NDK_VERSION=28.2.13676358 # the one the Android Gradle plugin uses too
API=28                    # Android 9; keep minSdk in app/build.gradle.kts the same
TARGET=aarch64-linux-android

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
NDK="${ANDROID_NDK_HOME:-$SDK/ndk/$NDK_VERSION}"
BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
OUT="$REPO/target/android"
PREFIX="$OUT/arm64-v8a"   # the finished libraries
LOGS="$OUT/logs"
[ -d "$BIN" ] || { echo "No NDK at $NDK" >&2; exit 1; }
mkdir -p "$OUT"/{downloads,src,build} "$PREFIX/lib/pkgconfig" "$LOGS"

# --- Tools ---------------------------------------------------------------
if [ ! -x "$OUT/tools/bin/meson" ]; then
    python3 -m venv "$OUT/tools"
    "$OUT/tools/bin/pip" -q install meson ninja packaging
fi
export PATH="$OUT/tools/bin:$PATH"
# fontconfig's build needs gperf. If it isn't installed, take Ubuntu's
# package without installing it.
if ! command -v gperf > /dev/null; then
    (cd "$OUT/tools" && apt-get -q download gperf && dpkg-deb -x gperf_*.deb gperf)
    ln -s ../gperf/usr/bin/gperf "$OUT/tools/bin/gperf"
fi

# Look for libraries only among ours, never this computer's.
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig:$PREFIX/share/pkgconfig"
export PKG_CONFIG_PATH=

# zlib comes with Android.
cat > "$PREFIX/lib/pkgconfig/zlib.pc" <<PC
Name: zlib
Description: zlib, part of Android
Version: 1.3.1
Libs: -lz
PC

cat > "$OUT/cross.ini" <<INI
[binaries]
c = '$BIN/$TARGET$API-clang'
cpp = '$BIN/$TARGET$API-clang++'
ar = '$BIN/llvm-ar'
strip = '$BIN/llvm-strip'
pkg-config = 'pkg-config'

[host_machine]
system = 'android'
cpu_family = 'aarch64'
cpu = 'aarch64'
endian = 'little'
INI

# --- C libraries ---------------------------------------------------------
with_meson() { # source folder, build folder, options...
    local src=$1 build=$2
    shift 2
    meson setup "$build" "$src" --cross-file "$OUT/cross.ini" \
        --prefix "$PREFIX" --libdir lib --buildtype release \
        --default-library static --prefer-static --wrap-mode nodownload \
        -Dc_args='-ffunction-sections -fdata-sections' "$@"
    meson compile -C "$build" -j 6
    meson install -C "$build" --no-rebuild ${INSTALL:-}
}

with_cmake() {
    local src=$1 build=$2
    shift 2
    cmake -S "$src" -B "$build" -G Ninja \
        -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
        -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-$API \
        -DCMAKE_INSTALL_PREFIX="$PREFIX" -DCMAKE_INSTALL_LIBDIR=lib \
        -DCMAKE_FIND_ROOT_PATH="$PREFIX" -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DBUILD_SHARED_LIBS=OFF "$@"
    cmake --build "$build" -j 6
    cmake --install "$build"
}

compile() { # name, source folder, build folder
    case $1 in
    libffi) with_meson "$2" "$3" ;;
    proxy-libintl) with_meson "$2" "$3" ;;
    pcre2) with_cmake "$2" "$3" -DPCRE2_BUILD_PCRE2GREP=OFF -DPCRE2_BUILD_TESTS=OFF \
        -DPCRE2_SUPPORT_JIT=OFF -DPCRE2_STATIC_PIC=ON -DCMAKE_POLICY_VERSION_MINIMUM=3.5 ;;
    expat) with_cmake "$2" "$3" -DEXPAT_BUILD_TOOLS=OFF -DEXPAT_BUILD_EXAMPLES=OFF \
        -DEXPAT_BUILD_TESTS=OFF -DEXPAT_SHARED_LIBS=OFF ;;
    # For SVG pictures (PDF pages, for example).
    libxml2) with_cmake "$2" "$3" -DLIBXML2_WITH_ICONV=OFF -DLIBXML2_WITH_LZMA=OFF \
        -DLIBXML2_WITH_ZLIB=OFF -DLIBXML2_WITH_PYTHON=OFF -DLIBXML2_WITH_TESTS=OFF \
        -DLIBXML2_WITH_PROGRAMS=OFF ;;
    libpng) with_cmake "$2" "$3" -DPNG_SHARED=OFF -DPNG_TESTS=OFF -DPNG_TOOLS=OFF ;;
    pixman) with_meson "$2" "$3" -Dtests=disabled -Ddemos=disabled ;;
    fribidi) with_meson "$2" "$3" -Dtests=false -Ddocs=false -Dbin=false ;;
    freetype) with_meson "$2" "$3" -Dpng=enabled -Dzlib=system -Dharfbuzz=disabled \
        -Dbrotli=disabled -Dbzip2=disabled ;;
    # Fonts: Android's own; Vesper adds the ones it brings along. The paths
    # are the phone's, so install nothing there: only the library and its
    # header files. (It would add a shared library too.)
    fontconfig) INSTALL="--tags devel" with_meson "$2" "$3" -Dtests=disabled -Dtools=disabled -Ddoc=disabled \
        -Dnls=disabled -Dcache-build=disabled -Diconv=disabled \
        -Ddefault-fonts-dirs=/system/fonts -Dbaseconfig-dir=/system/etc/fonts \
        -Dcache-dir=/data/data/io.github.yuhari278.vesper/cache/fontconfig ;;
    # glib only looks for libintl in its own folder.
    glib) cp -r "$OUT/src/proxy-libintl" "$2/subprojects/"
        with_meson "$2" "$3" -Dtests=false -Dintrospection=disabled -Dnls=disabled \
        -Dlibmount=disabled -Dselinux=disabled -Dman-pages=disabled \
        -Dglib_debug=disabled -Dsysprof=disabled ;;
    harfbuzz) with_meson "$2" "$3" -Dtests=disabled -Ddocs=disabled -Dutilities=disabled \
        -Dintrospection=disabled -Dicu=disabled -Dcairo=disabled \
        -Dfreetype=enabled -Dglib=enabled -Dgobject=disabled ;;
    cairo) with_meson "$2" "$3" -Dtests=disabled -Dfreetype=enabled -Dfontconfig=enabled \
        -Dpng=enabled -Dzlib=enabled -Dglib=enabled -Dxlib=disabled -Dxcb=disabled \
        -Dspectre=disabled -Dsymbol-lookup=disabled ;;
    pango) with_meson "$2" "$3" -Dintrospection=disabled -Dcairo=enabled \
        -Dfontconfig=enabled -Dfreetype=enabled -Dlibthai=disabled -Dxft=disabled \
        -Dbuild-testsuite=false -Dbuild-examples=false -Ddocumentation=false ;;
    esac
}

build_library() {
    local name=$1 version sum url
    local done="$PREFIX/.$name"
    [ -e "$done" ] && return
    read -r version sum url < <(awk -v n="$name" '$1 == n { print $2, $3, $4 }' "$HERE/sources.txt")
    local tar="$OUT/downloads/$name-$version.tar" src="$OUT/src/$name" build="$OUT/build/$name"
    [ -e "$tar" ] || curl -fsSL --retry 3 -o "$tar" "$url"
    echo "$sum  $tar" | sha256sum --quiet -c -
    rm -rf "$src" "$build"
    mkdir -p "$src"
    tar -xf "$tar" -C "$src" --strip-components 1
    compile "$name" "$src" "$build"
    touch "$done"
}

# Each row needs the ones above it; libraries in a row are built together.
ROWS=(
    "libffi pcre2 proxy-libintl expat libpng pixman fribidi libxml2"
    "freetype glib"
    "fontconfig harfbuzz"
    "cairo"
    "pango"
)
again=${1:-}
[ -z "$again" ] || rm -f "$PREFIX/.$again"
for row in "${ROWS[@]}"; do
    pids=()
    names=($row)
    for name in "${names[@]}"; do
        [ -e "$PREFIX/.$name" ] || echo "building $name"
        (build_library "$name") > "$LOGS/$name.log" 2>&1 &
        pids+=($!)
    done
    failed=
    for i in "${!pids[@]}"; do
        wait "${pids[$i]}" || { echo "${names[$i]} failed, see $LOGS/${names[$i]}.log" >&2; failed=1; }
    done
    [ -z "$failed" ] || exit 1
done
[ -z "${LIBRARIES_ONLY:-}" ] || exit 0

# --- The engine ----------------------------------------------------------
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/$TARGET$API-clang"
export CC_aarch64_linux_android="$BIN/$TARGET$API-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
# Put the C libraries into our one file, instead of loading 14 of them.
export SYSTEM_DEPS_LINK=static PKG_CONFIG_ALL_STATIC=1 PKG_CONFIG_ALLOW_CROSS=1
cargo build --release --manifest-path "$REPO/Cargo.toml" -p vesper-android --target $TARGET

JNI="$REPO/android/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$JNI"
"$BIN/llvm-strip" --strip-debug -o "$JNI/libvesper_android.so" \
    "$REPO/target/$TARGET/release/libvesper_android.so"
ls -lh "$JNI/libvesper_android.so"
