#!/bin/sh
# 配布用 tarball を作る: dist/rabbitdown-<version>-<arch>-linux.tar.gz
#
#   cargo build --release && packaging/linux/make-tarball.sh
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
target_dir=${CARGO_TARGET_DIR:-$root/target}
exe="$target_dir/release/rabbitdown"
[ -x "$exe" ] || { echo "$exe がありません。先に cargo build --release してください" >&2; exit 1; }

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)
arch=$(uname -m)
name="rabbitdown-$version-$arch-linux"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/$name/bin" "$work/$name/icons"
cp "$exe" "$work/$name/bin/"
strip "$work/$name/bin/rabbitdown" 2>/dev/null || true
cp "$root"/assets/icons/rabbitdown-*.png "$work/$name/icons/"
cp "$root/packaging/linux/rabbitdown.desktop" "$root/packaging/linux/install.sh" "$work/$name/"
cp "$root/README.md" "$root/LICENSE" "$work/$name/"

mkdir -p "$root/dist"
tar -C "$work" -czf "$root/dist/$name.tar.gz" "$name"
echo "作成しました: dist/$name.tar.gz"
