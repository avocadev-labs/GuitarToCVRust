#!/bin/sh
# Builds the release binary and wraps it in build/GuitarToCV.app (hand-rolled Info.plist with
# NSMicrophoneUsageDescription). Usage: scripts/bundle.sh
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
cargo build --release --quiet
APP=build/GuitarToCV.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/guitar_to_cv "$APP/Contents/MacOS/"
sed "s/@VERSION@/$VERSION/g" packaging/Info.plist > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"
echo "$APP"
