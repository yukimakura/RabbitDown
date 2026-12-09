#!/bin/sh
# リリースビルド用の依存パッケージ（Debian 11 / Ubuntu 20.04 以降の apt 系）。
# 配布バイナリの互換性のため、古い glibc（Debian 11 = 2.31）の環境でビルドする。
set -eu
export DEBIAN_FRONTEND=noninteractive

# Debian 11 はサポート終了済みで通常のミラーから外れつつあるため、アーカイブを使う
if grep -q 'VERSION_CODENAME=bullseye' /etc/os-release 2>/dev/null; then
    rm -f /etc/apt/sources.list.d/*
    cat > /etc/apt/sources.list <<'SRC'
deb http://archive.debian.org/debian bullseye main
deb http://archive.debian.org/debian bullseye-updates main
deb http://archive.debian.org/debian-security bullseye-security main
SRC
    echo 'Acquire::Check-Valid-Until "false";' > /etc/apt/apt.conf.d/99archive
fi

apt-get update
apt-get install -y --no-install-recommends \
    ca-certificates curl git file xz-utils build-essential pkg-config clang cmake \
    libssl-dev libzstd-dev libasound2-dev \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libx11-dev libx11-xcb-dev libxcb1-dev libxi-dev libxrandr-dev \
    libvulkan-dev libvulkan1 libfontconfig1-dev libfreetype6-dev xkb-data
