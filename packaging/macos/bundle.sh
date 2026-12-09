#!/bin/sh
# macOS 用の .app バンドルと dmg を作る（Intel / Apple Silicon 両対応のユニバーサルバイナリ）。
#
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
#   cargo build --release -p rabbitdown-app --target aarch64-apple-darwin
#   cargo build --release -p rabbitdown-app --target x86_64-apple-darwin
#   packaging/macos/bundle.sh
#
# 署名用の証明書が環境変数 MACOS_SIGN_IDENTITY にあれば、それで署名する（なければアドホック署名）。
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
target_dir=${CARGO_TARGET_DIR:-$root/target}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)
work="$target_dir/macos-bundle"
app="$work/RabbitDown.app"
rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$root/dist"

# ユニバーサルバイナリ（片方しかなければそれを使う）
bins=""
for t in aarch64-apple-darwin x86_64-apple-darwin; do
    b="$target_dir/$t/release/rabbitdown"
    [ -x "$b" ] && bins="$bins $b"
done
[ -n "$bins" ] || { echo "macOS 向けのビルドがありません" >&2; exit 1; }
# shellcheck disable=SC2086
lipo -create $bins -output "$app/Contents/MacOS/rabbitdown"

# アイコン（.icns）
iconset="$work/rabbitdown.iconset"
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
    sips -z $s $s "$root/assets/icons/rabbitdown.png" --out "$iconset/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z $d $d "$root/assets/icons/rabbitdown.png" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/rabbitdown.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>RabbitDown</string>
    <key>CFBundleDisplayName</key><string>RabbitDown</string>
    <key>CFBundleIdentifier</key><string>dev.rabbitdown.RabbitDown</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleExecutable</key><string>rabbitdown</string>
    <key>CFBundleIconFile</key><string>rabbitdown</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleLocalizations</key>
    <array><string>en</string><string>ja</string></array>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key><string>Markdown</string>
            <key>CFBundleTypeRole</key><string>Editor</string>
            <key>LSItemContentTypes</key>
            <array><string>net.daringfireball.markdown</string></array>
            <key>CFBundleTypeExtensions</key>
            <array><string>md</string><string>markdown</string></array>
        </dict>
    </array>
</dict>
</plist>
PLIST

codesign --force --deep --options runtime --sign "${MACOS_SIGN_IDENTITY:--}" "$app"

dmg="$root/dist/rabbitdown-$version-macos-universal.dmg"
staging="$work/dmg"
mkdir -p "$staging"
cp -R "$app" "$staging/"
cp "$root/LICENSE" "$staging/LICENSE.txt"
ln -s /Applications "$staging/Applications"
rm -f "$dmg"
hdiutil create -volname "RabbitDown" -srcfolder "$staging" -ov -format UDZO "$dmg"
echo "作成しました: $dmg"
