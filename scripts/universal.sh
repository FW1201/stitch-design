#!/bin/bash
# Run on macOS after rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail
for arch in aarch64 x86_64; do
  if [[ $(rustc -vV | awk '/^host:/ {print $2}') == "$arch-apple-darwin" ]]; then
    cargo build --locked --release --bin stitch-design
    host="target/release/stitch-design"
  else
    cargo build --locked --release --bin stitch-design --target "$arch-apple-darwin"
    guest="target/$arch-apple-darwin/release/stitch-design"
  fi
done
bash scripts/package-mac.sh
APP="dist/Stitch Design.app"
lipo -create "$host" "$guest" -output "$APP/Contents/MacOS/StitchDesign"
arches=$(lipo -archs "$APP/Contents/MacOS/StitchDesign")
[[ "$arches" == *arm64* && "$arches" == *x86_64* ]]
codesign --force --sign - "$APP"
codesign --verify --strict --deep "$APP"
ditto -c -k --keepParent "$APP" dist/Stitch-Design-macOS.zip
stage="$(mktemp -d 'target/dmg.XXXXXXXX')"
ditto "$APP" "$stage/Stitch Design.app"
ln -s /Applications "$stage/Applications"
cp README.md "$stage/使用說明.md"
disk="dist/Stitch-Design-macOS-Universal.dmg"
hdiutil create -volname "Stitch Design" -srcfolder "$stage" -format UDZO -fs HFS+ "$disk"
hdiutil verify "$disk"
