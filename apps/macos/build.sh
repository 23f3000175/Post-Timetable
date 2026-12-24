#!/usr/bin/env bash
# Builds "Post Timetable.app" and a disk image for sharing it. Needs a Mac with Xcode 16 or newer.
#   ./build.sh          → out/Post Timetable.app and out/PostTimetable.dmg
#   SIGN="Developer ID Application: …" ./build.sh   to sign with your own Apple certificate
set -euo pipefail
cd "$(dirname "$0")"
assets=../../shared/assets app="out/Post Timetable.app"
flags=(-c release --arch arm64 --arch x86_64 --product PostTimetable)
[ -n "${TESTING:-}" ] && flags+=(-Xswiftc -DTESTING)
swift build "${flags[@]}"

rm -rf out; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/Fonts"
cp "$(swift build "${flags[@]}" --show-bin-path)/PostTimetable" "$app/Contents/MacOS/"
cp Resources/Info.plist "$app/Contents/"
# Lets test builds talk to the stand-in platforms on this Mac.
[ -n "${TESTING:-}" ] && plutil -insert NSAppTransportSecurity -json '{"NSAllowsLocalNetworking":true}' "$app/Contents/Info.plist"
cp $assets/fonts/* "$app/Contents/Resources/Fonts/"

# The green of checkboxes and other standard controls.
xcrun actool Resources/Assets.xcassets --compile "$app/Contents/Resources" --platform macosx --minimum-deployment-target 14.0 --accent-color AccentColor --output-partial-info-plist out/accent.plist >/dev/null
rm out/accent.plist

# The icon in every size that macOS asks for.
set=out/icon.iconset; mkdir -p $set
for s in 16 32 128 256 512; do
  sips -z $s $s Resources/icon.png --out $set/icon_${s}x$s.png >/dev/null
  sips -z $((s * 2)) $((s * 2)) Resources/icon.png --out $set/icon_${s}x$s@2x.png >/dev/null
done
iconutil -c icns $set -o "$app/Contents/Resources/AppIcon.icns"; rm -r $set

if [ -n "${SIGN:-}" ]; then codesign --force --options runtime --timestamp --sign "$SIGN" "$app"; else codesign --force --sign - "$app"; fi
codesign --verify --strict "$app"

mkdir out/disk; cp -R "$app" out/disk/; ln -s /Applications out/disk/Applications
hdiutil create -quiet -volname "Post Timetable" -srcfolder out/disk -fs HFS+ -format UDZO out/PostTimetable.dmg
rm -r out/disk
echo "Ready: $app and out/PostTimetable.dmg"
