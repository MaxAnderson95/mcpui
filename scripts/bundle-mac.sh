#!/bin/sh
set -eu
bin=${1:-target/release/mcpui}
app=target/mcpui.app
version=${APP_VERSION:-$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml | head -n 1)}
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$bin" "$app/Contents/MacOS/mcpui"
cp assets/Info.plist "$app/Contents/Info.plist"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$(date -u +%Y%m%d%H%M%S)" "$app/Contents/Info.plist"
cp assets/mcpui.icns "$app/Contents/Resources/mcpui.icns"
python3 scripts/notices.py
cp target/THIRD-PARTY-NOTICES.txt "$app/Contents/Resources/"
identity=${CODESIGN_IDENTITY:--}
if [ "$identity" = - ]; then
  codesign --force --options runtime --sign "$identity" "$app"
else
  codesign --force --options runtime --timestamp --sign "$identity" "$app"
fi
codesign --verify --strict "$app"
