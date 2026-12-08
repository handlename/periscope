#!/bin/sh
# Builds Periscope.app, signs it ad hoc and zips it into dist/.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }

cargo build --release -p periscope

app=dist/Periscope.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/periscope "$app/Contents/MacOS/periscope"
sed "s/__VERSION__/$version/g" packaging/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null

codesign --force --deep -s - "$app"
codesign --verify --deep --strict "$app"

zip="dist/periscope-$version-aarch64-apple-darwin.zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
echo "$zip"
