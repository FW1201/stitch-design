# Shared by package-mac.sh and universal.sh. Without STITCH_SIGN_ID everything stays
# ad-hoc signed, as in CI. For a public build, run on the Mac that holds the certificate:
#   STITCH_SIGN_ID="Developer ID Application" STITCH_NOTARY_PROFILE=stitch-notary \
#     STITCH_MAC_DIST=dist/notarized bash scripts/universal.sh
# The profile is stored once with `xcrun notarytool store-credentials`. No password here.
SIGN_ID="${STITCH_SIGN_ID:--}"
NOTARY="${STITCH_NOTARY_PROFILE:-}"
if [[ -n "$NOTARY" && "$SIGN_ID" == "-" ]]; then
  echo "STITCH_NOTARY_PROFILE needs STITCH_SIGN_ID" >&2
  exit 1
fi
if [[ -n "$NOTARY" ]]; then
  # Before the long build: is the profile there and accepted?
  xcrun notarytool history --keychain-profile "$NOTARY" > /dev/null
fi
sign() {
  if [[ "$SIGN_ID" == "-" ]]; then
    codesign --force --sign - "$1"
  else
    codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$1"
  fi
}
# notarize FILE-TO-SEND ITEM-TO-STAPLE
notarize() {
  [[ -n "$NOTARY" ]] || return 0
  local answer status id
  answer=$(xcrun notarytool submit "$1" --keychain-profile "$NOTARY" --wait --output-format json) || true
  status=$(plutil -extract status raw - <<< "$answer" 2> /dev/null) || status="no answer"
  if [[ "$status" != "Accepted" ]]; then
    echo "Notarization of $1: $status" >&2
    echo "$answer" >&2
    if id=$(plutil -extract id raw - <<< "$answer" 2> /dev/null); then
      xcrun notarytool log "$id" --keychain-profile "$NOTARY" >&2 || true
    fi
    return 1
  fi
  xcrun stapler staple "$2"
  xcrun stapler validate "$2"
}
