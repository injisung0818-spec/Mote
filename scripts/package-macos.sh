#!/bin/bash
# 로컬 실행용 번들만 만들며 배포 인증서는 사용하지 않는다.
set -eu
cargo build --locked --release -p mote-client
bundle=target/release/Mote.app
mkdir -p "$bundle/Contents/MacOS"
cp target/release/mote-client "$bundle/Contents/MacOS/Mote"
cat > "$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Mote</string>
<key>CFBundleIdentifier</key><string>local.mote.gpui-spike</string>
<key>CFBundleName</key><string>Mote</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$bundle/Contents/Info.plist"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
