#!/usr/bin/env bash
# 生成 Linux AppDir 并用 appimagetool 打包成 AppImage。
# 用法：bash scripts/package-linux.sh <x86_64|aarch64> <rust-target> <output-dir> [version]
set -euo pipefail

ARCH="${1:?arch is required}"
TARGET="${2:?rust target is required}"
OUT_DIR="${3:?output dir is required}"
VERSION="${4:-0.1.0}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

BINARY="$ROOT/ilearn-desktop/target/$TARGET/release/ilearn-desktop"
WORK="${RUNNER_TEMP:-/tmp}/ilearn-appdir-$ARCH"
APPDIR="$WORK/ilearn-desktop.AppDir"

rm -rf "$WORK"
mkdir -p "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps"

cp "$BINARY" "$APPDIR/usr/bin/ilearn-desktop"
chmod +x "$APPDIR/usr/bin/ilearn-desktop"
cp "$ROOT/ilearn-gui/icons/128x128@2x.png" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps/ilearn-desktop.png"

cat > "$APPDIR/usr/share/applications/ilearn-desktop.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=学在吉大
Name[en]=iLearn JLU
Comment=学在吉大课程录播浏览器
Exec=ilearn-desktop
Icon=ilearn-desktop
Terminal=false
Categories=AudioVideo;Education;
StartupNotify=false
DESKTOP

# AppDir 规范要求根目录也放置 .desktop 和图标，appimagetool 会优先读取它们。
cp "$APPDIR/usr/share/applications/ilearn-desktop.desktop" "$APPDIR/ilearn-desktop.desktop"
cp "$APPDIR/usr/share/icons/hicolor/256x256/apps/ilearn-desktop.png" "$APPDIR/ilearn-desktop.png"

cat > "$APPDIR/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/ilearn-desktop" "$@"
APPRUN
chmod +x "$APPDIR/AppRun"

TOOL="${RUNNER_TEMP:-/tmp}/appimagetool-$ARCH.AppImage"
if [ ! -x "$TOOL" ]; then
  curl -fL --retry 3 --retry-delay 2 \
    -o "$TOOL" \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"
  chmod +x "$TOOL"
fi

APPIMAGE="$OUT_DIR/ilearn-desktop-linux-$ARCH.AppImage"
rm -f "$APPIMAGE"
VERSION="$VERSION" ARCH="$ARCH" "$TOOL" --appimage-extract-and-run --no-appstream "$APPDIR" "$APPIMAGE"
ls -lh "$APPIMAGE"
