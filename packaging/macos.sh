#!/usr/bin/env bash
set -euo pipefail
export MACOSX_DEPLOYMENT_TARGET=13.0
root=$(mktemp -d)
app="$root/RustGofteh.app"
bin="$app/Contents/MacOS"
res="$app/Contents/Resources"
mkdir -p "$bin" "$res" dist .build
version=$(awk -F'"' '/^version = / {print $2;exit}' app/Cargo.toml)
for cpu in arm64 x86_64; do
  rust="$cpu"
  if [[ "$cpu" = arm64 ]]; then rust=aarch64; fi
  cargo build --locked --release --manifest-path app/Cargo.toml --bin rustgofteh-engine --target "$rust-apple-darwin"
  swiftc -swift-version 5 -O -target "$cpu-apple-macosx13.0" app/src/Mac*.swift -o ".build/gui-$cpu"
done
lipo -create .build/gui-{arm64,x86_64} -output "$bin/RustGofteh"
lipo -create app/target/{aarch64,x86_64}-apple-darwin/release/rustgofteh-engine -output "$bin/rustgofteh-engine"
icons=.build/RustGofteh.iconset
mkdir -p "$icons"
for size in 16 32 128 256 512; do
  sips -z $size $size app/assets/tinyasr.png --out "$icons/icon_${size}x${size}.png" >/dev/null
  sips -z $((2*size)) $((2*size)) app/assets/tinyasr.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$res/RustGofteh.icns"
cp -R LICENSE THIRD_PARTY.md licenses vendor/tinyasr/LICENSE-EXCEPTION.md "$res/"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>RustGofteh</string>
<key>CFBundleIconFile</key><string>RustGofteh</string>
<key>CFBundleIdentifier</key><string>io.github.hamedsabzian.RustGofteh</string>
<key>CFBundleName</key><string>RustGofteh</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSMicrophoneUsageDescription</key><string>تبدیل آفلاین صدای شما به متن • Dictate offline on this Mac.</string>
</dict></plist>
EOF
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$bin/rustgofteh-engine"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ln -s /Applications "$root/Applications"
hdiutil create -ov -format UDZO -volname RustGofteh -srcfolder "$root" dist/RustGofteh-macOS.dmg
hdiutil verify dist/RustGofteh-macOS.dmg
lipo "$bin/RustGofteh" -verify_arch arm64 x86_64
lipo "$bin/rustgofteh-engine" -verify_arch arm64 x86_64
test "$("$bin/rustgofteh-engine" check)" = "fa en"
python3 - "$bin/RustGofteh" <<'PY'
import subprocess, sys
out = subprocess.check_output([sys.argv[1], '--smoke'], timeout=30)
assert b'desktop ready' in out
PY
