# RabbitDown 開発用コンテナ（Linux / Wayland + Vulkan）
FROM debian:trixie

ARG USER_UID=1000
ARG USER_GID=100

# GPUI(Linux) のビルド・実行に必要なパッケージ
#   - wayland / xkbcommon / vulkan / fontconfig / freetype: ウィンドウと描画
#   - libxcb / x11: x11 feature のリンク用
#   - mesa-vulkan-drivers: Intel/AMD の Vulkan ドライバ
#   - fonts-noto-cjk: 日本語フォント（ホストの NixOS フォントは見えないため）
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates curl git build-essential clang cmake pkg-config \
        libssl-dev libzstd-dev libsqlite3-dev \
        libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
        libx11-dev libx11-xcb-dev libxcb1-dev libxi-dev libxrandr-dev \
        libvulkan-dev mesa-vulkan-drivers vulkan-tools \
        libfontconfig-dev libfreetype-dev fonts-noto-cjk fonts-noto-core fonts-noto-color-emoji \
        libasound2-dev libgit2-dev \
    && rm -rf /var/lib/apt/lists/*

# ホストの uid/gid に合わせたユーザー（gid 100 = users は既存）
RUN (getent group ${USER_GID} || groupadd -g ${USER_GID} dev) \
    && useradd -m -u ${USER_UID} -g ${USER_GID} -s /bin/bash dev

ENV RUSTUP_HOME=/opt/rustup \
    CARGO_HOME=/opt/cargo \
    PATH=/opt/cargo/bin:$PATH \
    CARGO_TARGET_DIR=/target

# rustup 本体のみ入れ、ツールチェーンは rust-toolchain.toml に従う
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --no-modify-path --profile minimal --default-toolchain none \
    && mkdir -p /target /tmp/xdg && chmod 700 /tmp/xdg \
    && chown -R ${USER_UID}:${USER_GID} /opt/rustup /opt/cargo /target /tmp/xdg

USER dev
WORKDIR /workspace

COPY --chown=${USER_UID}:${USER_GID} rust-toolchain.toml /tmp/rust-toolchain.toml
RUN cd /tmp && rustup toolchain install && rustup show \
    && mkdir -p /opt/cargo/registry /opt/cargo/git
