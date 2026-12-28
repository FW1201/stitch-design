#!/bin/bash
set -euo pipefail
OUT="${STITCH_MAC_DIST:-dist}"
APP="$OUT/Stitch Design.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/stitch-design "$APP/Contents/MacOS/StitchDesign"
cp -R LICENSE licenses README.md "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>Stitch Design</string>
<key>CFBundleName</key><string>Stitch Design</string>
<key>CFBundleExecutable</key><string>StitchDesign</string>
<key>CFBundleIdentifier</key><string>io.github.fw1201.stitchdesign</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.15.1</string>
<key>CFBundleVersion</key><string>15.1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$APP"
codesign --verify --deep --strict "$APP"
ditto -c -k --keepParent "$APP" "$OUT/Stitch-Design-macOS.zip"
