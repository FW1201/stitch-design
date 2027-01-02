#!/bin/bash
set -euo pipefail
source scripts/version.sh
source scripts/sign-mac.sh
cargo build --locked --release --bin stitch-design
APP="$OUT/Stitch Design.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
BIN="$APP/Contents/MacOS/StitchDesign"
if [[ -n "${STITCH_GUEST_BIN:-}" ]]; then
  lipo -create "$TARGET/release/stitch-design" "$STITCH_GUEST_BIN" -output "$BIN"
  arches=$(lipo -archs "$BIN")
  [[ "$arches" == *arm64* && "$arches" == *x86_64* ]]
else
  cp "$TARGET/release/stitch-design" "$BIN"
fi
chmod 755 "$BIN"
cp assets/brand/StitchDesign.icns "$APP/Contents/Resources/"
cp -R LICENSE licenses README.md "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>Stitch Design</string>
<key>CFBundleDevelopmentRegion</key><string>zh-Hant</string>
<key>CFBundleLocalizations</key><array><string>zh-Hant</string></array>
<key>CFBundleName</key><string>Stitch Design</string>
<key>CFBundleExecutable</key><string>StitchDesign</string>
<key>CFBundleIconFile</key><string>StitchDesign.icns</string>
<key>CFBundleIdentifier</key><string>io.github.fw1201.stitchdesign</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>${VERSION#0.}</string>
<key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
<key>CFBundleDocumentTypes</key>
<array>
  <dict>
    <key>CFBundleTypeName</key><string>Stitch Design 作品</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>io.github.fw1201.stitchdesign.project</string></array>
  </dict>
  <dict>
    <key>CFBundleTypeName</key><string>Stitch Design 範本</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>io.github.fw1201.stitchdesign.template</string></array>
  </dict>
</array>
<key>UTExportedTypeDeclarations</key>
<array>
  <dict>
    <key>UTTypeIdentifier</key><string>io.github.fw1201.stitchdesign.project</string>
    <key>UTTypeDescription</key><string>Stitch Design 作品</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string><string>public.content</string></array>
    <key>UTTypeTagSpecification</key>
    <dict><key>public.filename-extension</key><array><string>stitch</string></array></dict>
  </dict>
  <dict>
    <key>UTTypeIdentifier</key><string>io.github.fw1201.stitchdesign.template</string>
    <key>UTTypeDescription</key><string>Stitch Design 範本</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string><string>public.content</string></array>
    <key>UTTypeTagSpecification</key>
    <dict><key>public.filename-extension</key><array><string>stitchtemplate</string></array></dict>
  </dict>
</array>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$APP/Contents/Info.plist"
sign "$APP"
codesign --verify --deep --strict "$APP"
ZIP="$OUT/Stitch-Design-macOS.zip"
ditto -c -k --keepParent "$APP" "$ZIP"
if [[ -n "$NOTARY" ]]; then
  # The ticket is attached to the app, so the archive is made again around it.
  notarize "$ZIP" "$APP"
  rm "$ZIP"
  ditto -c -k --keepParent "$APP" "$ZIP"
fi
