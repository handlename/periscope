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

# Compile packaging/icon/periscope.icon into Assets.car (macOS 26 Liquid Glass)
# and a fallback periscope.icns (macOS 14-15); see packaging/icon/README.md.
mkdir -p "$app/Contents/Resources"
partial_plist=$(mktemp)
xcrun actool packaging/icon/periscope.icon \
  --compile "$app/Contents/Resources" \
  --platform macosx \
  --minimum-deployment-target 14.0 \
  --app-icon periscope \
  --output-partial-info-plist "$partial_plist" >/dev/null
rm -f "$partial_plist"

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
