#!/bin/sh
set -eu
bin=${1:-target/release/mcpui}
app=target/mcpui.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$bin" "$app/Contents/MacOS/mcpui"
cp assets/Info.plist "$app/Contents/Info.plist"
cp assets/mcpui.icns "$app/Contents/Resources/mcpui.icns"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
