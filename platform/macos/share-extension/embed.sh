#!/bin/sh
# Embed and sign the Share provider in a fresh macOS Tauri app bundle.
set -eu

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  printf '%s\n' "Usage: sh $0 /path/to/Homebase.app [codesign identity]" >&2
  exit 2
fi
app=$1
identity=${2:--}
if [ "$identity" = "-" ]; then
  timestamp=--timestamp=none
else
  timestamp=--timestamp
fi
base=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
plist=$app/Contents/Info.plist
destination=$app/Contents/PlugIns/HomebaseShare.appex

if [ ! -f "$plist" ] || [ -e "$destination" ]; then
  printf '%s\n' "Use a fresh Homebase app bundle without an embedded share extension." >&2
  exit 2
fi
if ! /usr/libexec/PlistBuddy -c 'Print :CFBundleURLTypes' "$plist" | grep -Eq '^[[:space:]]*homebase-capture[[:space:]]*$'; then
  printf '%s\n' "The containing app needs the Homebase capture scheme in Info.plist." >&2
  exit 2
fi
identifier=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")
executable=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$plist")
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")
build=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$plist")
entitlements=$base/entitlements.plist

if [ -z "${DEVELOPER_DIR:-}" ] && [ -d /Applications/Xcode.app/Contents/Developer ]; then
  DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
  export DEVELOPER_DIR
fi
scratch=$(mktemp -d "${TMPDIR:-/tmp}/homebase-share.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT HUP INT TERM
extension=$scratch/HomebaseShare.appex
mkdir -p "$extension/Contents/MacOS"
cp "$base/Info.plist" "$extension/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $identifier.share" \
  -c "Set :CFBundleShortVersionString $version" -c "Set :CFBundleVersion $build" "$extension/Contents/Info.plist"

sdk=$(xcrun --sdk macosx --show-sdk-path)
archs=$(xcrun lipo -archs "$app/Contents/MacOS/$executable")
for arch in $archs; do
  xcrun --sdk macosx swiftc -sdk "$sdk" -target "$arch-apple-macosx13.3" \
    -module-cache-path "$scratch/module-cache" -application-extension -parse-as-library -O \
    -Xlinker -e -Xlinker _NSExtensionMain -framework Foundation -framework AppKit \
    "$base/ShareHandoff.swift" "$base/ShareViewController.swift" -o "$scratch/binary-$arch"
done
xcrun lipo -create "$scratch"/binary-* -output "$extension/Contents/MacOS/HomebaseShare"
chmod 755 "$extension/Contents/MacOS/HomebaseShare"

/usr/bin/codesign --force --sign "$identity" "$timestamp" --options runtime \
  --entitlements "$entitlements" "$extension"
mkdir -p "$app/Contents/PlugIns"
/usr/bin/ditto "$extension" "$destination"
/usr/bin/codesign --force --sign "$identity" "$timestamp" --options runtime \
  --preserve-metadata=entitlements "$app"
/usr/bin/codesign --verify --strict --deep "$app"
