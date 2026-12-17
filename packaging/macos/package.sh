#!/usr/bin/env bash
# Package Clash Verge GP for macOS (.app + .dmg) with bundled Mihomo core and AppIcon.icns.
# Usage: ./packaging/macos/package.sh [arch] [rust_target]
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="0.1.0"
ARCH="${1:-$(uname -m)}"
RUST_TARGET="${2:-}"
APP_NAME="Clash Verge GP"
DMG_STAGE="${ROOT_DIR}/dist/dmg-stage-${ARCH}"
BUNDLE="${DMG_STAGE}/${APP_NAME}.app"
DMG_OUT="${ROOT_DIR}/dist/ClashVergeGP-${VERSION}-macos-${ARCH}.dmg"

TARGET_ARCH_OVERRIDE="${ARCH}" "${ROOT_DIR}/scripts/fetch-core.sh"

if [[ -n "${RUST_TARGET}" ]]; then
  cargo build --release --target "${RUST_TARGET}" --manifest-path "${ROOT_DIR}/Cargo.toml"
  BIN_PATH="${ROOT_DIR}/target/${RUST_TARGET}/release/clash-verge-gp"
else
  cargo build --release --manifest-path "${ROOT_DIR}/Cargo.toml"
  BIN_PATH="${ROOT_DIR}/target/release/clash-verge-gp"
fi

rm -rf "${DMG_STAGE}"
mkdir -p "${BUNDLE}/Contents/MacOS" "${BUNDLE}/Contents/Resources"

cp "${BIN_PATH}" "${BUNDLE}/Contents/MacOS/clash-verge-gp"
cp "${ROOT_DIR}/resources/mihomo" "${BUNDLE}/Contents/Resources/mihomo"
for geo in geoip.metadb geoip.dat geosite.dat country.mmdb; do
  if [[ -f "${ROOT_DIR}/resources/${geo}" ]]; then
    cp "${ROOT_DIR}/resources/${geo}" "${BUNDLE}/Contents/Resources/${geo}"
  fi
done
chmod +x "${BUNDLE}/Contents/MacOS/clash-verge-gp" "${BUNDLE}/Contents/Resources/mihomo"

# Build multi-resolution AppIcon.icns from assets/app-icon.png using macOS sips + iconutil.
ICON_PNG="${ROOT_DIR}/assets/app-icon.png"
if [[ -f "${ICON_PNG}" ]]; then
  ICONSET="${ROOT_DIR}/dist/AppIcon-${ARCH}.iconset"
  rm -rf "${ICONSET}"
  mkdir -p "${ICONSET}"
  for sz in 16 32 128 256 512; do
    sips -z "${sz}" "${sz}" "${ICON_PNG}" --out "${ICONSET}/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "${sz2}" "${sz2}" "${ICON_PNG}" --out "${ICONSET}/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "${ICONSET}" -o "${BUNDLE}/Contents/Resources/AppIcon.icns"
  rm -rf "${ICONSET}"
fi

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
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

# Ad-hoc sign the app bundle (required by Apple Silicon macOS).
codesign --force --deep --sign - "${BUNDLE}"

# Add Applications symlink inside DMG for classic drag-to-install UX.
ln -s /Applications "${DMG_STAGE}/Applications"

rm -f "${DMG_OUT}"
hdiutil create -volname "${APP_NAME}" -srcfolder "${DMG_STAGE}" -ov -format UDZO "${DMG_OUT}"
rm -rf "${DMG_STAGE}"
echo "Created macOS installer: ${DMG_OUT}"
