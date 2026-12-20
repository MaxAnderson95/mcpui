#!/bin/sh
# Prints the directory holding Sparkle.framework and bin/sign_update, downloading and verifying the pinned release into .cache/sparkle the first time.
set -eu
version=2.11.0
sha256=34940e60a4f8a0b1c3bcbb8a6ecc15a0708b55d0b667e9a3bfc732df354bb89e
cd "$(dirname "$0")/.."
dir="$PWD/.cache/sparkle/$version"
if [ ! -d "$dir/Sparkle.framework" ]; then
  tmp=$(mktemp -d "${TMPDIR:-/tmp}/sparkle.XXXXXX")
  trap 'rm -rf "$tmp"' EXIT
  curl -fsSL --retry 3 -o "$tmp/sparkle.tar.xz" "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz"
  echo "$sha256  $tmp/sparkle.tar.xz" | shasum -a 256 -c - >&2
  mkdir "$tmp/sparkle"
  tar -xJf "$tmp/sparkle.tar.xz" -C "$tmp/sparkle"
  mkdir -p "$(dirname "$dir")"
  rm -rf "$dir"
  mv "$tmp/sparkle" "$dir"
fi
printf '%s\n' "$dir"
