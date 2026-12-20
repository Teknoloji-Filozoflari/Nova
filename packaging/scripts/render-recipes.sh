#!/usr/bin/env bash
# Render the AUR PKGBUILDs (+ .SRCINFO) and the Homebrew formula for a release.
#
# Usage: render-recipes.sh <tag> <out-dir> [SHA256SUMS.txt] [source.tar.gz]
#
#   tag            release tag, e.g. v0.3.5 (must already be on GitHub unless
#                  both files below are given)
#   out-dir        where aur/ and homebrew/ are written
#   SHA256SUMS.txt the release's checksum file; downloaded when omitted
#   source.tar.gz  GitHub's tag archive (…/archive/refs/tags/<tag>.tar.gz);
#                  downloaded when omitted
#
# Output:
#   <out-dir>/aur/nova-launcher/{PKGBUILD,.SRCINFO}       build from source
#   <out-dir>/aur/nova-launcher-bin/{PKGBUILD,.SRCINFO}   prebuilt release archive
#   <out-dir>/homebrew/nova-launcher.rb                   tap formula (source build)
set -euo pipefail

TAG="${1:?tag (e.g. v0.3.5)}"
OUT_DIR="${2:?out-dir}"
SUMS="${3:-}"
SOURCE="${4:-}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
REPO_URL="https://github.com/Teknoloji-Filozoflari/Nova"

case "$TAG" in
  v[0-9]*.[0-9]*.[0-9]*) ;;
  *) echo "tag must look like vMAJOR.MINOR.PATCH: $TAG" >&2; exit 1 ;;
esac
VERSION="${TAG#v}"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

if [ -z "$SUMS" ]; then
  SUMS="$WORK/SHA256SUMS.txt"
  curl -sSfL -o "$SUMS" "$REPO_URL/releases/download/$TAG/SHA256SUMS.txt"
fi
if [ -z "$SOURCE" ]; then
  SOURCE="$WORK/source.tar.gz"
  curl -sSfL -o "$SOURCE" "$REPO_URL/archive/refs/tags/$TAG.tar.gz"
fi

sum_of() {
  local asset="$1" hash
  hash="$(awk -v a="$asset" '$2 == a || $2 == "*"a { print $1 }' "$SUMS")"
  if ! [[ "$hash" =~ ^[0-9a-f]{64}$ ]]; then
    echo "no SHA-256 for $asset in $SUMS" >&2
    exit 1
  fi
  echo "$hash"
}

SHA_X86_64="$(sum_of "nova-$TAG-x86_64-unknown-linux-gnu.tar.gz")"
SHA_AARCH64="$(sum_of "nova-$TAG-aarch64-unknown-linux-gnu.tar.gz")"
SHA_SOURCE="$(sha256sum "$SOURCE" | awk '{print $1}')"

render() {
  local template="$1" dest="$2"
  mkdir -p "$(dirname "$dest")"
  sed \
    -e "s/@VERSION@/$VERSION/g" \
    -e "s/@SHA256_SOURCE@/$SHA_SOURCE/g" \
    -e "s/@SHA256_X86_64@/$SHA_X86_64/g" \
    -e "s/@SHA256_AARCH64@/$SHA_AARCH64/g" \
    "$template" > "$dest"
  if grep -q '@[A-Z0-9_]*@' "$dest"; then
    echo "unfilled placeholder in $dest" >&2
    exit 1
  fi
}

for pkg in nova-launcher nova-launcher-bin; do
  render "$ROOT/packaging/aur/$pkg/PKGBUILD.in" "$OUT_DIR/aur/$pkg/PKGBUILD"
  render "$ROOT/packaging/aur/$pkg/.SRCINFO.in" "$OUT_DIR/aur/$pkg/.SRCINFO"
done
render "$ROOT/packaging/homebrew/nova-launcher.rb.in" "$OUT_DIR/homebrew/nova-launcher.rb"

echo "rendered $TAG recipes into $OUT_DIR"
