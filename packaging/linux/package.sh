#!/usr/bin/env bash
# Package Clash Verge GP for Linux (.deb + .tar.gz) with bundled Mihomo core.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="0.1.0"
ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
DIST="${ROOT_DIR}/dist"
STAGE="${DIST}/deb-stage"
DEB_OUT="${DIST}/clash-verge-gp_${VERSION}_${ARCH}.deb"
TAR_OUT="${DIST}/ClashVergeGP-${VERSION}-linux-${ARCH}.tar.gz"

if [[ ! -f "${ROOT_DIR}/resources/mihomo" ]]; then
  "${ROOT_DIR}/scripts/fetch-core.sh"
fi

cargo build --release --manifest-path "${ROOT_DIR}/Cargo.toml"

# 1. Portable tar.gz
rm -rf "${DIST}/portable-linux"
mkdir -p "${DIST}/portable-linux/resources"
cp "${ROOT_DIR}/target/release/clash-verge-gp" "${DIST}/portable-linux/clash-verge-gp"
cp "${ROOT_DIR}/resources/mihomo" "${DIST}/portable-linux/resources/mihomo"
for geo in geoip.metadb geoip.dat geosite.dat country.mmdb; do
  if [[ -f "${ROOT_DIR}/resources/${geo}" ]]; then
    cp "${ROOT_DIR}/resources/${geo}" "${DIST}/portable-linux/resources/${geo}"
  fi
done
chmod +x "${DIST}/portable-linux/clash-verge-gp" "${DIST}/portable-linux/resources/mihomo"
tar -C "${DIST}/portable-linux" -czf "${TAR_OUT}" .
echo "Created Linux archive: ${TAR_OUT}"

# 2. Debian .deb package
if command -v dpkg-deb >/dev/null 2>&1; then
  rm -rf "${STAGE}"
  mkdir -p "${STAGE}/DEBIAN" "${STAGE}/opt/clash-verge-gp/resources" "${STAGE}/usr/bin" "${STAGE}/usr/share/applications" "${STAGE}/usr/share/icons/hicolor/256x256/apps"

  cp "${ROOT_DIR}/target/release/clash-verge-gp" "${STAGE}/opt/clash-verge-gp/clash-verge-gp"
  cp "${ROOT_DIR}/resources/mihomo" "${STAGE}/opt/clash-verge-gp/resources/mihomo"
  for geo in geoip.metadb geoip.dat geosite.dat country.mmdb; do
    if [[ -f "${ROOT_DIR}/resources/${geo}" ]]; then
      cp "${ROOT_DIR}/resources/${geo}" "${STAGE}/opt/clash-verge-gp/resources/${geo}"
    fi
  done
  if [[ -f "${ROOT_DIR}/assets/app-icon.png" ]]; then
    cp "${ROOT_DIR}/assets/app-icon.png" "${STAGE}/usr/share/icons/hicolor/256x256/apps/clash-verge-gp.png"
  fi
  chmod +x "${STAGE}/opt/clash-verge-gp/clash-verge-gp" "${STAGE}/opt/clash-verge-gp/resources/mihomo"
  ln -sf /opt/clash-verge-gp/clash-verge-gp "${STAGE}/usr/bin/clash-verge-gp"

  cat > "${STAGE}/DEBIAN/control" <<EOF
Package: clash-verge-gp
Version: ${VERSION}
Section: net
Priority: optional
Architecture: ${ARCH}
Maintainer: Clash Verge GP
Description: A cross-platform Clash (Mihomo) GUI client built with Rust and GPUI.
EOF

  cat > "${STAGE}/usr/share/applications/clash-verge-gp.desktop" <<EOF
[Desktop Entry]
Name=Clash Verge GP
Comment=Clash (Mihomo) GUI Client
Exec=/opt/clash-verge-gp/clash-verge-gp
Icon=clash-verge-gp
Terminal=false
Type=Application
Categories=Network;
EOF

  dpkg-deb --build "${STAGE}" "${DEB_OUT}"
  rm -rf "${STAGE}"
  echo "Created Debian package: ${DEB_OUT}"
fi
