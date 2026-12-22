#!/bin/sh
# Builds dist/ViewZero.app for Apple and Intel Macs. Needs Rust and Xcode's command line tools.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=12.3
target=${CARGO_TARGET_DIR:-target}
for cpu in aarch64 x86_64; do
  rustup target add "$cpu-apple-darwin"
  cargo build --release --locked --target "$cpu-apple-darwin"
done
app=dist/ViewZero.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/ViewZero" \
  "$target/aarch64-apple-darwin/release/viewzero" "$target/x86_64-apple-darwin/release/viewzero"
icons=$target/ViewZero.iconset
mkdir -p "$icons"
sips -s format png assets/viewzero.ico --out "$target/icon.png" >/dev/null
for size in 16 32 128 256; do
  sips -z $size $size "$target/icon.png" --out "$icons/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double "$target/icon.png" --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/ViewZero.icns"
cp NOTICE.txt "$app/Contents/Resources/"
# macOS closes an app that uses the camera or microphone without these descriptions.
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>ViewZero</string>
<key>CFBundleExecutable</key><string>ViewZero</string>
<key>CFBundleIdentifier</key><string>app.viewzero.browser</string>
<key>CFBundleIconFile</key><string>ViewZero</string>
<key>NSHumanReadableCopyright</key><string>Copyright (c) 2026 Murat Mehmeti</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>12.3</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSCameraUsageDescription</key><string>A website you allowed wants to use your camera.</string>
<key>NSMicrophoneUsageDescription</key><string>A website you allowed wants to use your microphone.</string>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
</dict></plist>
PLIST
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" "dist/ViewZero_${version}_mac.zip"
lipo -info "$app/Contents/MacOS/ViewZero"
du -sh "$app"
