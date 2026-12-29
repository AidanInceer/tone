#!/bin/sh
# Makes Tone.app from a built program.
# Usage: tools/mac/bundle.sh <program> <version> <output folder>
set -e
root="$(cd "$(dirname "$0")/../.." && pwd)"
app="$3/Tone.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp "$1" "$app/MacOS/Tone"
chmod +x "$app/MacOS/Tone"
icons="$(mktemp -d)/tone.iconset"
mkdir -p "$icons"
for n in 16 32 128 256 512; do
  sips -z $n $n "$root/design/logo/tone-256.png" --out "$icons/icon_${n}x$n.png" > /dev/null
  sips -z $((n * 2)) $((n * 2)) "$root/design/logo/tone-256.png" --out "$icons/icon_${n}x$n@2x.png" > /dev/null
done
iconutil -c icns "$icons" -o "$app/Resources/tone.icns"
cat > "$app/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Tone</string>
<key>CFBundleDisplayName</key><string>Tone</string>
<key>CFBundleIdentifier</key><string>io.github.aidaninceer.tone</string>
<key>CFBundleExecutable</key><string>Tone</string>
<key>CFBundleIconFile</key><string>tone</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$2</string>
<key>CFBundleVersion</key><string>$2</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.photography</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
# A signature without an Apple account. Macs with an Apple chip do not start a program without any signature.
codesign --force --sign - "$3/Tone.app"
