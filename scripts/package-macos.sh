#!/usr/bin/env bash
# 将两个 macOS 目标架构的二进制合成 Universal .app，并打包为 DMG。
# 用法：bash scripts/package-macos.sh <version> <output-dir>
set -euo pipefail

VERSION="${1:?version is required}"
OUT_DIR="${2:?output dir is required}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

WORK="${RUNNER_TEMP:-/tmp}/ilearn-macos-package"
APP="$WORK/ilearn-desktop.app"
BIN_AARCH64="$ROOT/ilearn-desktop/target/aarch64-apple-darwin/release/ilearn-desktop"
BIN_X86_64="$ROOT/ilearn-desktop/target/x86_64-apple-darwin/release/ilearn-desktop"

rm -rf "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create "$BIN_AARCH64" "$BIN_X86_64" -output "$APP/Contents/MacOS/ilearn-desktop"
chmod +x "$APP/Contents/MacOS/ilearn-desktop"
cp "$ROOT/ilearn-gui/icons/icon.icns" "$APP/Contents/Resources/icon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleDisplayName</key>
  <string>学在吉大</string>
  <key>CFBundleExecutable</key>
  <string>ilearn-desktop</string>
  <key>CFBundleIconFile</key>
  <string>icon</string>
  <key>CFBundleIdentifier</key>
  <string>com.jlu.ilearn</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>学在吉大</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>10.15</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

# 未签名应用在 Apple Silicon 上无法直接启动，这里做 ad-hoc 签名。
codesign --force --deep --sign - "$APP"

DMG="$OUT_DIR/ilearn-desktop-macos-universal.dmg"
rm -f "$DMG"
hdiutil create -volname "学在吉大" -srcfolder "$APP" -ov -format UDZO "$DMG"
ls -lh "$DMG"
