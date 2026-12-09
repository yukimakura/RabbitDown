#!/bin/sh
# RabbitDown のインストール / アンインストール（Linux 汎用）
#
#   ./install.sh                 # ~/.local にインストール（root なら /usr/local）
#   ./install.sh --prefix /opt/rabbitdown
#   ./install.sh --uninstall     # 同じ prefix から削除
#
# 実行ファイル・.desktop・アイコンを置くだけで、ほかのファイルは変更しない。
set -eu

here=$(cd "$(dirname "$0")" && pwd)
if [ "$(id -u)" = "0" ]; then prefix=/usr/local; else prefix="$HOME/.local"; fi
mode=install

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) prefix=$2; shift 2 ;;
        --prefix=*) prefix=${1#--prefix=}; shift ;;
        --uninstall) mode=uninstall; shift ;;
        -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
        *) echo "不明なオプション: $1" >&2; exit 1 ;;
    esac
done

bin="$prefix/bin"
apps="$prefix/share/applications"
icons="$prefix/share/icons/hicolor"
sizes="16 32 48 64 128 256 512"

# 実行ファイルとアイコンの場所（tarball 展開後 / リポジトリ内のどちらでも動くように）
find_file() {
    for c in "$@"; do [ -e "$c" ] && { echo "$c"; return; }; done
    return 1
}

refresh_caches() {
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" 2>/dev/null || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$icons" 2>/dev/null || true
}

if [ "$mode" = uninstall ]; then
    rm -f "$bin/rabbitdown" "$apps/rabbitdown.desktop"
    for s in $sizes; do rm -f "$icons/${s}x${s}/apps/rabbitdown.png"; done
    refresh_caches
    echo "RabbitDown を $prefix から削除しました"
    exit 0
fi

exe=$(find_file "$here/bin/rabbitdown" "$here/../../target/release/rabbitdown") || {
    echo "実行ファイルが見つかりません。先に cargo build --release してください" >&2
    exit 1
}
icon_dir=$(find_file "$here/icons" "$here/../../assets/icons")
desktop=$(find_file "$here/rabbitdown.desktop" "$here/share/applications/rabbitdown.desktop")

install -Dm755 "$exe" "$bin/rabbitdown"
install -Dm644 "$desktop" "$apps/rabbitdown.desktop"
for s in $sizes; do
    install -Dm644 "$icon_dir/rabbitdown-$s.png" "$icons/${s}x${s}/apps/rabbitdown.png"
done
refresh_caches

echo "RabbitDown を $prefix にインストールしました"
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "注意: $bin が PATH に含まれていません" ;;
esac
