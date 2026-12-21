#!/usr/bin/env bash
# Fills in the Homebrew cask and formula templates for a release from its
# assets (.github/workflows/release.yml; docs/releases.md).
#
# usage: packaging/homebrew/render.sh <version> <owner/repo> <assets-dir> <out-dir>
set -euo pipefail

if [ "$#" -ne 4 ]; then
  echo "usage: $0 <version> <owner/repo> <assets-dir> <out-dir>" >&2
  exit 2
fi
version="$1"
repo="$2"
assets="$3"
out="$4"
templates="$(cd "$(dirname "$0")" && pwd)"

checksum() {
  local file="$assets/$1"
  if [ ! -f "$file" ]; then
    echo "render.sh: missing release asset $file" >&2
    return 1
  fi
  if command -v sha256sum >/dev/null; then
    sha256sum "$file" | cut -d ' ' -f 1
  else
    shasum -a 256 "$file" | cut -d ' ' -f 1
  fi
}

server_checksum() {
  checksum "macro-tracker-server-$version-$1.tar.gz"
}

dmg_sha="$(checksum "macro-tracker-$version-universal.dmg")"
darwin_arm64_sha="$(server_checksum darwin-arm64)"
darwin_x64_sha="$(server_checksum darwin-x64)"
linux_arm64_sha="$(server_checksum linux-arm64)"
linux_x64_sha="$(server_checksum linux-x64)"

mkdir -p "$out"
render() {
  sed -e "s|@VERSION@|$version|g" \
    -e "s|@REPO@|$repo|g" \
    -e "s|@SHA256@|$dmg_sha|g" \
    -e "s|@SHA256_DARWIN_ARM64@|$darwin_arm64_sha|g" \
    -e "s|@SHA256_DARWIN_X64@|$darwin_x64_sha|g" \
    -e "s|@SHA256_LINUX_ARM64@|$linux_arm64_sha|g" \
    -e "s|@SHA256_LINUX_X64@|$linux_x64_sha|g" \
    "$templates/$1.rb.in" >"$out/$1.rb"
  if grep -q '@[A-Z0-9_]*@' "$out/$1.rb"; then
    echo "render.sh: unfilled placeholder in $out/$1.rb" >&2
    return 1
  fi
}

render macro-tracker
render macro-tracker-server
