#!/bin/bash
# Charted for Linux.
#   scripts/linux.sh build                 binaries in dist/
#   scripts/linux.sh install [PREFIX]      default ~/.local (use sudo for /usr/local)
#   scripts/linux.sh uninstall [PREFIX]
#   scripts/linux.sh appimage              self-contained AppImage in dist/
# Debian 13 packages: build-essential cmake pkg-config git curl cargo libleptonica-dev qt6-base-dev
#   qt6-declarative-dev qt6-wayland qml6-module-qtquick{,-controls,-layouts,-dialogs,-templates,-window}
#   qml6-module-qtqml-workerscript qml6-module-qt-labs-folderlistmodel fonts-dejavu-core fonts-noto-core fonts-noto-cjk
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
W=$ROOT/target/linux
DIST=$ROOT/dist
MODELS=${CHARTED_MODELS:-$ROOT/android/app/src/main/assets/tessdata}
JOBS=${JOBS:-2}
die() { echo "linux.sh: $*" >&2; exit 1; }
need() { for t in "$@"; do command -v "$t" >/dev/null || die "missing tool: $t"; done; }

build() {
    need cargo cmake git pkg-config
    pkg-config --exists lept || die "install libleptonica-dev"
    [ -f "$MODELS/eng.traineddata" ] && [ -f "$MODELS/osd.traineddata" ] ||
        die "no models in $MODELS (run scripts/android-tesseract.sh or set CHARTED_MODELS)"
    # Debian ships Tesseract 5.5, which dropped a line of an Arabic page; build the pinned 5.3.4.
    if [ ! -e "$W/tess/lib/libtesseract.so" ]; then
        [ -d "$W/src" ] || git clone --depth 1 -b 5.3.4 https://github.com/tesseract-ocr/tesseract "$W/src"
        cmake -S "$W/src" -B "$W/tess-build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$W/tess" \
            -DCMAKE_INSTALL_LIBDIR=lib -DBUILD_SHARED_LIBS=ON -DBUILD_TRAINING_TOOLS=OFF \
            -DDISABLE_CURL=ON -DDISABLE_ARCHIVE=ON
        cmake --build "$W/tess-build" --target install -j "$JOBS"
    fi
    RUSTFLAGS="-L $W/tess/lib -C link-arg=-Wl,-rpath,\$ORIGIN/../lib/charted" \
        cargo build --release -j "$JOBS" --manifest-path "$ROOT/Cargo.toml" --target-dir "$W/cargo" -p charted-cli --features libtess
    cmake -S "$ROOT/desktop" -B "$W/qt" -DCMAKE_BUILD_TYPE=Release
    cmake --build "$W/qt" -j "$JOBS"
    rm -rf "$DIST/bin" "$DIST/lib" "$DIST/share"
    mkdir -p "$DIST/bin" "$DIST/lib/charted" "$DIST/lib/charted/tessdata" "$DIST/share/applications"
    cp "$W/qt/charted" "$W/cargo/release/charted-cli" "$DIST/bin/"
    cp -a "$W"/tess/lib/libtesseract.so* "$DIST/lib/charted/"
    cp "$MODELS"/*.traineddata "$DIST/lib/charted/tessdata/"
    printf '[Desktop Entry]\nType=Application\nName=Charted\nExec=charted\nIcon=charted\nCategories=Office;\n' \
        >"$DIST/share/applications/charted.desktop"
    mkdir -p "$DIST/share/icons/hicolor/scalable/apps"
    echo '<svg xmlns="http://www.w3.org/2000/svg" viewBox="18 18 72 72"><rect x="18" y="18" width="72" height="72" rx="16" fill="#000"/><path d="M38,32 Q38,29 41,29 H60 L71,40 V76 Q71,79 68,79 H41 Q38,79 38,76 Z" fill="#FFD6C2"/><path d="M60 29L71 40H63Q60 40 60 37Z" fill="#E8A58A"/><path d="M45 43H54M45 68H64" stroke="#5A230D" stroke-width="3.5" stroke-linecap="round"/><path d="M30 55H79" stroke="#000" stroke-width="10" stroke-linecap="round"/><path d="M30 55H79" stroke="#7FE0C8" stroke-width="5" stroke-linecap="round"/></svg>' \
        >"$DIST/share/icons/hicolor/scalable/apps/charted.svg"
    echo "built: $DIST"
}

FILES="bin/charted bin/charted-cli lib/charted share/applications/charted.desktop share/icons/hicolor/scalable/apps/charted.svg"

install_app() {
    [ -x "$DIST/bin/charted" ] || die "run '$0 build' first (without sudo)"
    local p=$1
    for f in $FILES; do
        mkdir -p "$p/$(dirname "$f")"
        rm -rf "${p:?}/$f"
        cp -a "$DIST/$f" "$p/$f"
    done
    # An absolute path, so the menu entry works even if PREFIX/bin is not on PATH.
    sed -i "s|^Exec=.*|Exec=\"$p/bin/charted\"|" "$p/share/applications/charted.desktop"
    echo "installed in $p (run: $p/bin/charted)"
}

# Licence texts for everything in the AppImage, plus where the source of each system package is.
licenses() {
    local L=$1/usr/share/licenses/charted f pkg src ver
    mkdir -p "$L/system" "$L/rust"
    cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$L/"
    cp "$W/src/LICENSE" "$L/Tesseract-LICENSE"
    cp -rL /usr/share/common-licenses "$L/common"
    echo "Source code of the bundled system packages (LGPL and others):" >"$L/SOURCES.txt"
    echo "Tesseract 5.3.4: https://github.com/tesseract-ocr/tesseract/tree/5.3.4" >>"$L/SOURCES.txt"
    # Every library, plugin and font copied from this machine, traced back to its package.
    while IFS= read -r f; do
        pkg=$(dpkg -S "*/$f" 2>/dev/null | head -n1 | cut -d: -f1) || true
        [ -n "$pkg" ] || { case $f in libtesseract*) continue ;; esac; die "no package (so no licence) for $f"; }
        [ -f "$L/system/$pkg" ] && continue
        cp -L "/usr/share/doc/$pkg/copyright" "$L/system/$pkg" || die "no copyright file for $pkg"
        read -r src ver < <(dpkg-query -W -f='${source:Package} ${source:Version}\n' "$pkg" | head -n1)
        . /etc/os-release
        if [ "$ID" = ubuntu ]; then echo "$src $ver: https://launchpad.net/ubuntu/+source/$src/$ver" >>"$L/SOURCES.txt"
        else echo "$src $ver: https://snapshot.debian.org/package/$src/$ver/" >>"$L/SOURCES.txt"; fi
    done < <(find "$1/usr/lib" "$1/usr/plugins" "$1/usr/qml" "$1/usr/share/fonts" -type f \
                 \( -name '*.so*' -o -name '*.ttf' -o -name '*.otf' -o -name '*.ttc' \) -printf '%f\n' | sort -u)
    # Rust crates carry their own notices.
    cargo metadata --format-version 1 --manifest-path "$ROOT/Cargo.toml" | python3 -c '
import json, os, shutil, sys
for p in json.load(sys.stdin)["packages"]:
    d = os.path.dirname(p["manifest_path"])
    for n in os.listdir(d):
        if n.upper().startswith(("LICENSE", "LICENCE", "NOTICE", "COPYING")) and os.path.isfile(os.path.join(d, n)):
            shutil.copy(os.path.join(d, n), os.path.join(sys.argv[1], p["name"] + "-" + p["version"] + "-" + n))
' "$L/rust"
}

appimage() {
    build
    need qmake6 curl ldd dpkg python3
    local A=$W/Charted.AppDir
    rm -rf "$A"
    mkdir -p "$A/usr/lib" "$A/usr/share/fonts" "$A/usr/etc"
    cp -a "$DIST/bin" "$DIST/share" "$A/usr/"
    cp -aL "$DIST"/lib/charted/libtesseract.so* "$A/usr/lib/"
    cp -a "$DIST/lib/charted/tessdata" "$A/usr/lib/tessdata"
    local plugins qml loader
    plugins=$(qmake6 -query QT_INSTALL_PLUGINS)
    qml=$(qmake6 -query QT_INSTALL_QML)
    mkdir -p "$A/usr/plugins" "$A/usr/qml"
    for d in platforms imageformats iconengines platformthemes platforminputcontexts \
             wayland-shell-integration wayland-graphics-integration-client xcbglintegrations; do
        [ -d "$plugins/$d" ] && cp -rL "$plugins/$d" "$A/usr/plugins/"
    done
    [ -f "$A/usr/plugins/platforms/libqxcb.so" ] || die "Qt X11 plugin missing"
    ls "$A"/usr/plugins/platforms/libqwayland* >/dev/null 2>&1 || die "install qt6-wayland"
    # GTK's theme plugin would drag in GTK and its own data files.
    rm -f "$A"/usr/plugins/platformthemes/libqgtk3.so
    cp -rL "$qml/QtQuick" "$qml/QtQml" "$A/usr/qml/"
    [ -d "$qml/Qt" ] && cp -rL "$qml/Qt" "$A/usr/qml/"

    # Every library of every binary and plugin, the C library and its loader included.
    local lib
    while IFS= read -r lib; do
        cp -Ln "$lib" "$A/usr/lib/" 2>/dev/null || true
    done < <(find "$A/usr/bin" "$A/usr/plugins" "$A/usr/qml" "$A/usr/lib" -type f \( -name '*.so*' -o -perm -u+x \) \
                 -exec env LD_LIBRARY_PATH="$A/usr/lib" ldd {} \; 2>/dev/null |
             awk '/=> \//{print $3} /^[[:space:]]*\/.*ld-linux/{print $1}' | grep -v "^$A" | sort -u)
    loader=$(cd "$A/usr/lib" && ls ld-linux* | head -1)
    [ -n "$loader" ] || die "no dynamic loader found"

    cp -rL /usr/share/X11/xkb "$A/usr/share/xkb"
    [ -d /usr/share/X11/locale ] && cp -rL /usr/share/X11/locale "$A/usr/share/xlocale"
    for d in truetype/dejavu truetype/noto opentype/noto; do
        [ -d "/usr/share/fonts/$d" ] && cp -rL "/usr/share/fonts/$d" "$A/usr/share/fonts/$(basename "$(dirname "$d")")-$(basename "$d")"
    done
    fc-list 2>/dev/null | grep -qi 'cjk' || echo "warning: no CJK font; install fonts-noto-cjk" >&2
    cat >"$A/usr/etc/fonts.conf" <<'XML'
<?xml version="1.0"?>
<fontconfig>
  <dir prefix="relative">../share/fonts</dir>
  <dir>/usr/share/fonts</dir>
  <cachedir prefix="xdg">fontconfig</cachedir>
  <alias><family>sans-serif</family><prefer><family>DejaVu Sans</family><family>Noto Sans</family></prefer></alias>
  <alias><family>serif</family><prefer><family>DejaVu Serif</family></prefer></alias>
</fontconfig>
XML

    cat >"$A/usr/run" <<EOF2
#!/bin/sh
# usr/run PROGRAM ARGS: start it with the bundled loader and libraries only.
U=\$(dirname "\$(readlink -f "\$0")")
P=\$1; shift
export CHARTED_TESSDATA="\$U/lib/tessdata"
exec "\$U/lib/$loader" --inhibit-cache --library-path "\$U/lib" "\$U/bin/\$P" "\$@"
EOF2
    cat >"$A/usr/cli" <<'EOF2'
#!/bin/sh
exec "$(dirname "$(readlink -f "$0")")/run" charted-cli "$@"
EOF2
    cat >"$A/AppRun" <<'EOF2'
#!/bin/sh
U=$(dirname "$(readlink -f "$0")")/usr
case "${1:-}" in
  scan|watch|list|text|export|image|trash|restore|empty-trash|languages|words|fix|help|--help|-h)
    exec "$U/run" charted-cli "$@" ;;
esac
export CHARTED_CLI="$U/cli"
export QT_PLUGIN_PATH="$U/plugins" QML_IMPORT_PATH="$U/qml" QML2_IMPORT_PATH="$U/qml"
export QT_QUICK_BACKEND=software   # needs no graphics driver from the host
export FONTCONFIG_FILE="$U/etc/fonts.conf" XKB_CONFIG_ROOT="$U/share/xkb" XLOCALEDIR="$U/share/xlocale"
unset QT_QPA_PLATFORMTHEME QT_STYLE_OVERRIDE
exec "$U/run" charted "$@"
EOF2
    chmod +x "$A/AppRun" "$A/usr/run" "$A/usr/cli"
    cp "$A/usr/share/applications/charted.desktop" "$A/usr/share/icons/hicolor/scalable/apps/charted.svg" "$A/"

    # appimagetool wants a PNG icon; draw the same mark as the SVG.
    python3 - "$A/charted.png" <<'PY'
import struct, sys, zlib
def pixel(px, py):
    x, y = 18 + px * 72 / 256, 18 + py * 72 / 256
    def bar(r): return (x - min(max(x, 30), 79)) ** 2 + (y - 55) ** 2 <= r * r
    colour = "000000"
    if 38 <= x < 71 and 29 <= y < 79 and x - y <= 31:
        colour = "ffd6c2"
        if x >= 60 and y < 40: colour = "e8a58a"
        if 45 <= x < 54 and 41.5 <= y < 44.5 or 45 <= x < 64 and 66.5 <= y < 69.5: colour = "5a230d"
    if bar(5): colour = "000000"
    if bar(2.5): colour = "7fe0c8"
    return bytes.fromhex(colour)
rows = b"".join(b"\0" + b"".join(pixel(x, y) for x in range(256)) for y in range(256))
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
with open(sys.argv[1], "wb") as f:
    f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 256, 256, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
PY
    licenses "$A"
    chmod -R a+rX "$A"   # a strict umask would leave files other users cannot read
    # Safeguard 1: nothing may resolve outside the bundle.
    local f out
    while IFS= read -r f; do
        out=$("$A/usr/lib/$loader" --inhibit-cache --library-path "$A/usr/lib" --list "$f" 2>&1) || die "cannot load $f: $out"
        if echo "$out" | grep -E 'not found|=> /' | grep -vF "=> $A/"; then die "$f needs the host libraries above"; fi
    done < <(find "$A/usr/bin" "$A/usr/plugins" "$A/usr/qml" -type f \( -name '*.so' -o -path '*/bin/*' \))
    # Safeguard 2: both faces must really start, with an empty environment.
    env -i HOME="$W/smoke" "$A/AppRun" languages | grep -qw en || die "command-line smoke test failed"
    local rc=0
    env -i HOME="$W/smoke" QT_QPA_PLATFORM=offscreen timeout 8 "$A/AppRun" >"$W/smoke.log" 2>&1 || rc=$?
    if [ "$rc" != 124 ] || grep -qE 'is not installed|Cannot load|failed to load' "$W/smoke.log"; then
        cat "$W/smoke.log" >&2; die "window smoke test failed"
    fi

    local tool=${APPIMAGETOOL:-$W/appimagetool}
    if [ ! -x "$tool" ]; then
        curl -fL -o "$tool.part" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$(uname -m).AppImage"
        mv "$tool.part" "$tool"; chmod +x "$tool"
    fi
    echo "appimagetool sha256: $(sha256sum "$tool" | cut -d' ' -f1)"
    [ -z "${APPIMAGETOOL_SHA256:-}" ] || echo "$APPIMAGETOOL_SHA256  $tool" | sha256sum -c - >/dev/null || die "appimagetool checksum mismatch"
    local image=$DIST/Charted-$(uname -m).AppImage
    ARCH=$(uname -m) APPIMAGE_EXTRACT_AND_RUN=1 "$tool" "$A" "$image"
    (cd "$DIST" && sha256sum "$(basename "$image")" >"$(basename "$image").sha256")
    echo "made: $image"
}

case "${1:-}" in
    build) build ;;
    install) install_app "${2:-$HOME/.local}" ;;
    uninstall) p=${2:-$HOME/.local}; for f in $FILES; do rm -rf "${p:?}/$f"; done; echo "removed from $p (your scans are kept)" ;;
    appimage) appimage ;;
    *) sed -n '2,10p' "$0"; exit 1 ;;
esac
