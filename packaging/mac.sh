#!/bin/sh
# Builds dist/ViewZero.app for this Mac. Needs Rust and Xcode's command line tools.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked
app=dist/ViewZero.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "${CARGO_TARGET_DIR:-target}/release/viewzero" "$app/Contents/MacOS/ViewZero"
cp NOTICE.txt "$app/Contents/Resources/"
# macOS closes an app that uses the camera or microphone without these descriptions.
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>ViewZero</string>
<key>CFBundleExecutable</key><string>ViewZero</string>
<key>CFBundleIdentifier</key><string>app.viewzero.browser</string>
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
du -sh "$app"
