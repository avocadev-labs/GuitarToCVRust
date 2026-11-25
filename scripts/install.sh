#!/bin/sh
# Bundles, installs to /Applications/Avocado/Hardware Companions, re-signs with the stable
# "Avocado Local Signing" identity (so the microphone grant survives reinstalls) and reopens.
# Usage: scripts/install.sh
set -eu
cd "$(dirname "$0")/.."
IDENTITY="Avocado Local Signing"
DEST="/Applications/Avocado/Hardware Companions"
APP_NAME=GuitarToCV.app
BUILT=$(scripts/bundle.sh)
# Quit gracefully first so the app switches its CV outputs off and saves its settings.
osascript -e 'if application id "com.dorcula.guitartocv" is running then tell application id "com.dorcula.guitartocv" to quit' >/dev/null 2>&1 || true
for _ in 1 2 3 4 5 6 7 8 9 10; do pgrep -xq guitar_to_cv || break; sleep 0.5; done
rm -rf "${DEST:?}/$APP_NAME"
cp -R "$BUILT" "$DEST/"
codesign --force --deep --identifier com.dorcula.guitartocv -s "$IDENTITY" "$DEST/$APP_NAME"
codesign --verify --strict "$DEST/$APP_NAME"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST/$APP_NAME"
open "$DEST/$APP_NAME"
echo "installed $DEST/$APP_NAME"
