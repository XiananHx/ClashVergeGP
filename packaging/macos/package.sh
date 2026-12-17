#!/usr/bin/env bash
# Package Clash Verge GP for macOS (.app + .dmg) with bundled Mihomo core.
# Usage: ./packaging/macos/package.sh [arch] [rust_target]
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="0.1.0"
ARCH="${1:-$(uname -m)}"
RUST_TARGET="${2:-}"
APP_NAME="Clash Verge GP"
BUNDLE="${ROOT_DIR}/dist/${APP_NAME}.app"
DMG_OUT="${ROOT_DIR}/dist/ClashVergeGP-${VERSION}-macos-${ARCH}.dmg"

TARGET_ARCH_OVERRIDE="${ARCH}" "${ROOT_DIR}/scripts/fetch-core.sh"

if [[ -n "${RUST_TARGET}" ]]; then
  cargo build --release --target "${RUST_TARGET}" --manifest-path "${ROOT_DIR}/Cargo.toml"
  BIN_PATH="${ROOT_DIR}/target/${RUST_TARGET}/release/clash-verge-gp"
else
  cargo build --release --manifest-path "${ROOT_DIR}/Cargo.toml"
  BIN_PATH="${ROOT_DIR}/target/release/clash-verge-gp"
fi

rm -rf "${BUNDLE}"
mkdir -p "${BUNDLE}/Contents/MacOS" "${BUNDLE}/Contents/Resources"

cp "${BIN_PATH}" "${BUNDLE}/Contents/MacOS/clash-verge-gp"
cp "${ROOT_DIR}/resources/mihomo" "${BUNDLE}/Contents/Resources/mihomo"
chmod +x "${BUNDLE}/Contents/MacOS/clash-verge-gp" "${BUNDLE}/Contents/Resources/mihomo"

cat > "${BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleIdentifier</key>
  <string>io.github.clash-verge-gp</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>clash-verge-gp</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

rm -f "${DMG_OUT}"
# Ad-hoc sign the app bundle (required by Apple Silicon macOS).
codesign --force --deep --sign - "${BUNDLE}"
hdiutil create -volname "${APP_NAME}" -srcfolder "${BUNDLE}" -ov -format UDZO "${DMG_OUT}"
echo "Created macOS installer: ${DMG_OUT}"
