#!/bin/bash
# Packs the Mac app: one program for Apple Silicon and Intel (the two
# release builds joined with lipo), wrapped in "Graphing Calculator.app",
# signed ad hoc (no Apple developer account) and zipped with ditto, which
# keeps the bundle's permissions and signature. The zip is what the app's
# Update menu downloads on a Mac.
#
#   macos/package.sh ARM64_BINARY X86_64_BINARY BUILD_NUMBER OUT_DIR
set -euo pipefail
arm="$1"; intel="$2"; build="${3:-0}"; out="$4"
here="$(cd "$(dirname "$0")" && pwd)"
app="$out/Graphing Calculator.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "$arm" "$intel" -output "$app/Contents/MacOS/graphcalc"
chmod 755 "$app/Contents/MacOS/graphcalc"
sed "s/@BUILD@/$build/g" "$here/Info.plist" > "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
plutil -lint "$app/Contents/Info.plist"

codesign --force --deep --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"
lipo -info "$app/Contents/MacOS/graphcalc"

rm -f "$out/graphcalc-macos.zip"
(cd "$out" && ditto -c -k --sequesterRsrc --keepParent "Graphing Calculator.app" graphcalc-macos.zip)
ls -l "$out/graphcalc-macos.zip"
