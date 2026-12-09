#!/bin/sh
# AppImage を作る: dist/rabbitdown-<version>-<arch>.AppImage
#
# 実行時に読み込まれるライブラリ（Vulkan ローダー・xkbcommon・xcb の周辺）を同梱する。
# GPU ドライバ（Mesa など）・libwayland-client・glibc は利用者の環境のものを使う。
#
#   cargo build --release -p rabbitdown-app && packaging/linux/build-appimage.sh
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
target_dir=${CARGO_TARGET_DIR:-$root/target}
exe="$target_dir/release/rabbitdown"
[ -x "$exe" ] || { echo "$exe がありません。先に cargo build --release してください" >&2; exit 1; }

arch=$(uname -m)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)
work="$target_dir/appimage"
rm -rf "$work"
mkdir -p "$work" "$root/dist"

# linuxdeploy（FUSE なしでも動くよう展開して実行する）
linuxdeploy=${LINUXDEPLOY:-$work/linuxdeploy-$arch.AppImage}
if [ ! -x "$linuxdeploy" ]; then
    curl -fsSL -o "$linuxdeploy" \
        "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-$arch.AppImage"
    chmod +x "$linuxdeploy"
fi
export APPIMAGE_EXTRACT_AND_RUN=1

# アイコン（.desktop の Icon=rabbitdown に合わせたファイル名で渡す）

for s in 16 32 48 64 128 256 512; do
    mkdir -p "$work/icons/${s}x${s}"
    cp "$root/assets/icons/rabbitdown-$s.png" "$work/icons/${s}x${s}/rabbitdown.png"
done

# dlopen されるため ldd に出てこないライブラリを明示的に同梱する。
# libwayland-client は同梱しない: システムの Mesa（Vulkan ドライバ）が新しい版の関数を使うため、
# 古い版を同梱すると読み込みに失敗する。Wayland 環境や Mesa があれば必ず入っている。
lib_args=""
for lib in libvulkan.so.1 libxkbcommon.so.0 libxkbcommon-x11.so.0; do
    path=$(ldconfig -p | awk -v l="$lib" '$1 == l { print $NF; exit }')
    if [ -n "$path" ]; then
        lib_args="$lib_args --library $path"
    else
        echo "警告: $lib が見つからないため同梱しません" >&2
    fi
done

cd "$work"

# キーボード配列データ（xkb）を同梱し、システムに無い場合だけそれを使う。
# 無いと xkbcommon がキー配列を作れず起動できない。
mkdir -p AppDir/usr/share/X11 AppDir/apprun-hooks
if [ -d /usr/share/X11/xkb ]; then
    cp -r /usr/share/X11/xkb AppDir/usr/share/X11/
else
    echo "警告: /usr/share/X11/xkb が無いため xkb データを同梱しません" >&2
fi
cat > AppDir/apprun-hooks/rabbitdown-xkb.sh <<'HOOK'
if [ ! -d /usr/share/X11/xkb ] && [ -z "${XKB_CONFIG_ROOT:-}" ]; then
    # APPDIR は AppImage のランタイムが設定する。展開して直接実行した場合は AppRun の場所を使う
    export XKB_CONFIG_ROOT="${APPDIR:-$this_dir}/usr/share/X11/xkb"
fi
HOOK

# shellcheck disable=SC2086
"$linuxdeploy" \
    --appdir AppDir \
    --executable "$exe" \
    --desktop-file "$root/packaging/linux/rabbitdown.desktop" \
    --icon-file "$work/icons/256x256/rabbitdown.png" \
    $lib_args

# その他のサイズのアイコンも入れておく
for s in 16 32 48 64 128 512; do
    install -Dm644 "$work/icons/${s}x${s}/rabbitdown.png" \
        "AppDir/usr/share/icons/hicolor/${s}x${s}/apps/rabbitdown.png"
done

out="$root/dist/rabbitdown-$version-$arch.AppImage"
# shellcheck disable=SC2086
LDAI_OUTPUT="$out" OUTPUT="$out" "$linuxdeploy" --appdir AppDir --output appimage
chmod +x "$out"
echo "作成しました: $out"
