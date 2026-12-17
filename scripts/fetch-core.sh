#!/usr/bin/env bash
# Downloads the latest Mihomo core into ./resources/mihomo so it can be bundled
# directly inside macOS (.app / .dmg) or Linux (.AppImage / .deb) packages.
set -euo pipefail

MIRROR="${1:-}"
REPO="https://github.com/MetaCubeX/mihomo/releases"

apply_mirror() {
  if [[ -n "$MIRROR" ]]; then
    echo "${MIRROR%/}/$1"
  else
    echo "$1"
  fi
}

OS="$(uname -s)"
ARCH="${TARGET_ARCH_OVERRIDE:-$(uname -m)}"

case "$OS" in
  Darwin) TARGET_OS="darwin" ;;
  Linux)  TARGET_OS="linux" ;;
  *) echo "Unsupported OS: $OS" >&2; exit 1 ;;
esac

case "$ARCH" in
  x86_64|amd64)  TARGET_ARCH="amd64"; FLAVOR="-compatible" ;;
  arm64|aarch64) TARGET_ARCH="arm64"; FLAVOR="" ;;
  *) echo "Unsupported ARCH: $ARCH" >&2; exit 1 ;;
esac

VERSION="$(curl -fsSL "$(apply_mirror "$REPO/latest/download/version.txt")" | tr -d '[:space:]')"
ASSET="mihomo-${TARGET_OS}-${TARGET_ARCH}${FLAVOR}-${VERSION}.gz"
URL="$(apply_mirror "$REPO/download/${VERSION}/${ASSET}")"

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="${ROOT_DIR}/resources"
mkdir -p "$OUT_DIR"

echo "Downloading ${URL} ..."
curl -fsSL "$URL" | gunzip > "${OUT_DIR}/mihomo"
chmod +x "${OUT_DIR}/mihomo"
echo "Bundled Mihomo ${VERSION} -> ${OUT_DIR}/mihomo"

# Bundle GeoIP / GeoSite databases so Mihomo starts cleanly offline without hitting GitHub.
GEO_REPO="https://github.com/MetaCubeX/meta-rules-dat/releases/latest/download"
for geo in geoip.metadb geoip.dat geosite.dat country.mmdb; do
  if [[ ! -f "${OUT_DIR}/${geo}" ]]; then
    echo "Downloading ${geo} ..."
    curl -fsSL "$(apply_mirror "${GEO_REPO}/${geo}")" -o "${OUT_DIR}/${geo}"
  fi
done
