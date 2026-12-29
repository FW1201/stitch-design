# Shared by both macOS packaging entry points, run from the repository root.
VERSION=$(awk -F'"' '/^version = "/ {print $2; exit}' Cargo.toml)
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
OUT="${STITCH_MAC_DIST:-dist/$VERSION}"
TARGET="${CARGO_TARGET_DIR:-target}"
