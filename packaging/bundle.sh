#!/bin/sh
# Builds Periscope.app, signs it ad hoc and zips it into dist/.
# With `dev`, builds "Periscope Dev.app" into dist/ instead: a debug build
# with the development MCP server, under its own bundle ID, not zipped.
set -eu

dev=${1:-}

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }

if [ "$dev" = dev ]; then
  cargo build -p periscope --features dev-mcp
  binary=target/debug/periscope
  app="dist/Periscope Dev.app"
  name="Periscope Dev"
  id=me.handlena.periscope.dev
else
  cargo build --release -p periscope
  binary=target/release/periscope
  # The development MCP server (feature dev-mcp) must never ship.
  if strings "$binary" | grep -q periscope-dev-mcp; then
    echo "the release binary contains the dev MCP server" >&2
    exit 1
  fi
  app=dist/Periscope.app
  name=Periscope
  id=me.handlena.periscope
fi

rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$binary" "$app/Contents/MacOS/periscope"
sed -e "s/__VERSION__/$version/g" -e "s/__NAME__/$name/g" -e "s/__ID__/$id/g" \
  packaging/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null

# packaging/icon/periscope-1024.png is rendered from periscope.svg; see
# packaging/icon/README.md.
iconset=$(mktemp -d)/periscope.iconset
mkdir -p "$iconset" "$app/Contents/Resources"
for size in 16 32 128 256 512; do
  sips -z $size $size packaging/icon/periscope-1024.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double packaging/icon/periscope-1024.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/periscope.icns"
rm -rf "$(dirname "$iconset")"

codesign --force --deep -s - "$app"
codesign --verify --deep --strict "$app"
if [ "$dev" = dev ]; then
  echo "$app"
  exit 0
fi

zip="dist/periscope-$version-aarch64-apple-darwin.zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
echo "$zip"
