#!/usr/bin/env sh
set -eu

REPO="jsonmen/chryzantema"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"
VERSION=""

usage() {
  cat <<'EOF'
Usage: install.sh [--dir DIR] [--version TAG]

Downloads and installs the prebuilt chryzantema (openai-inference) binary
from GitHub Releases and verifies its SHA-256 checksum when available.

Options:
  --dir DIR      Install directory (default: $HOME/.local/bin)
  --version TAG  Specific release tag to install (default: latest)
  -h, --help     Show this help message
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --dir)
      [ "$#" -ge 2 ] || { echo "Missing argument for --dir" >&2; exit 1; }
      INSTALL_DIR="$2"
      shift 2
      ;;
    --version)
      [ "$#" -ge 2 ] || { echo "Missing argument for --version" >&2; exit 1; }
      VERSION="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "Missing required command: $1" >&2
    exit 1
  }
}

need_cmd curl
need_cmd tar

OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}/${ARCH}" in
  Linux/x86_64)
    TARGET="x86_64-linux"
    ;;
  *)
    echo "Unsupported platform: ${OS}/${ARCH}. Prebuilt binaries currently target Linux x86_64." >&2
    echo "Build from source with Nix instead: nix run github:${REPO}" >&2
    exit 1
    ;;
esac

if [ -n "$VERSION" ]; then
  TAG="$VERSION"
else
  TAG="$(
    curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
      | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
      | head -n1
  )"
fi

[ -n "$TAG" ] || {
  echo "Failed to determine release tag for ${REPO}." >&2
  exit 1
}

ASSET="chryzantema-${TAG}-${TARGET}-openai.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading ${ASSET}..."
curl -fsSL "${BASE_URL}/${ASSET}" -o "${TMP_DIR}/${ASSET}"

if curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt" 2>/dev/null; then
  EXPECTED_HASH="$(awk -v file="$ASSET" '$2 == file || $2 == ("./" file) { print $1; exit }' "${TMP_DIR}/SHA256SUMS.txt")"
  if [ -n "$EXPECTED_HASH" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL_HASH="$(sha256sum "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
      ACTUAL_HASH="$(shasum -a 256 "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
    else
      ACTUAL_HASH=""
    fi

    if [ -n "$ACTUAL_HASH" ]; then
      [ "$ACTUAL_HASH" = "$EXPECTED_HASH" ] || {
        echo "Checksum mismatch for ${ASSET}!" >&2
        exit 1
      }
      echo "Checksum verified."
    fi
  fi
fi

mkdir -p "$INSTALL_DIR"
tar -xzf "${TMP_DIR}/${ASSET}" -C "$INSTALL_DIR"

if [ -f "${INSTALL_DIR}/chryzantema" ]; then
  chmod +x "${INSTALL_DIR}/chryzantema"
fi

echo "Installed chryzantema ${TAG} to ${INSTALL_DIR}/chryzantema"

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    echo "Note: ${INSTALL_DIR} is not in your PATH. Add it to your shell config:"
    echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac
