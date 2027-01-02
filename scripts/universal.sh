#!/bin/bash
# Run on macOS after rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail
source scripts/version.sh
source scripts/sign-mac.sh
case "$(rustc -vV | awk '/^host:/ {print $2}')" in
  aarch64-apple-darwin) guest=x86_64-apple-darwin ;;
  x86_64-apple-darwin) guest=aarch64-apple-darwin ;;
  *) exit 1 ;;
esac
guest_dir="${STITCH_GUEST_TARGET_DIR:-$TARGET}"
cargo build --locked --release --bin stitch-design --target "$guest" --target-dir "$guest_dir"
STITCH_GUEST_BIN="$guest_dir/$guest/release/stitch-design" bash scripts/package-mac.sh
APP="$OUT/Stitch Design.app"
stage="$(mktemp -d 'target/dmg.XXXXXXXX')"
ditto "$APP" "$stage/Stitch Design.app"
ln -s /Applications "$stage/Applications"
cp README.md "$stage/使用說明.md"
disk="$OUT/Stitch-Design-macOS-Universal.dmg"
hdiutil create -ov -volname "Stitch Design" -srcfolder "$stage" -format UDZO -fs HFS+ "$disk"
if [[ "$SIGN_ID" != "-" ]]; then
  sign "$disk"
  notarize "$disk" "$disk"
fi
hdiutil verify "$disk"
