#!/bin/sh
set -eu
bin=${1:-target/release/mcpui}
app=target/mcpui.app
version=${APP_VERSION:-$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml | head -n 1)}
sparkle_dir=$(sh scripts/sparkle.sh)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
install -m 755 "$bin" "$app/Contents/MacOS/mcpui"
# build.rs adds the cache's rpath for cargo run and cargo test; the bundle loads Sparkle from Contents/Frameworks.
install_name_tool -delete_rpath "$sparkle_dir" "$app/Contents/MacOS/mcpui"
sparkle="$app/Contents/Frameworks/Sparkle.framework"
cp -R "$sparkle_dir/Sparkle.framework" "$sparkle"
# Sparkle only needs its XPC services in sandboxed apps.
rm -rf "$sparkle/Versions/B/XPCServices" "$sparkle/XPCServices"
cp assets/Info.plist "$app/Contents/Info.plist"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$(date -u +%Y%m%d%H%M%S)" "$app/Contents/Info.plist"
cp assets/mcpui.icns "$app/Contents/Resources/mcpui.icns"
python3 scripts/notices.py
{
  cat target/THIRD-PARTY-NOTICES.txt
  printf '## Sparkle %s: LICENSE\n\n' "$(basename "$sparkle_dir")"
  cat "$sparkle_dir/LICENSE"
} > "$app/Contents/Resources/THIRD-PARTY-NOTICES.txt"
identity=${CODESIGN_IDENTITY:--}
sign() {
  if [ "$identity" = - ]; then
    codesign --force --options runtime --sign "$identity" "$1"
  else
    codesign --force --options runtime --timestamp --sign "$identity" "$1"
  fi
}
# Inside out: Sparkle's helpers, then the framework, then the app. --deep would sign them all alike.
sign "$sparkle/Versions/B/Autoupdate"
sign "$sparkle/Versions/B/Updater.app"
sign "$sparkle"
if [ "$identity" = - ]; then
  # Library validation rejects an ad hoc Sparkle.framework, because ad hoc code has no Team ID to match.
  codesign --force --options runtime --entitlements assets/ad-hoc.entitlements --sign - "$app"
else
  sign "$app"
fi
codesign --verify --strict "$app"
