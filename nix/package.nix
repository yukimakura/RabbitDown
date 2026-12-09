{
  lib,
  rustPlatform,
  pkg-config,
  cmake,
  makeWrapper,
  wayland,
  libxkbcommon,
  vulkan-loader,
  fontconfig,
  freetype,
  libGL,
  xorg,
  openssl,
  zstd,
  alsa-lib,
}:

let
  # 実行時に dlopen されるライブラリ（Vulkan・Wayland・X11）
  runtimeLibs = [
    vulkan-loader
    wayland
    libxkbcommon
    libGL
    xorg.libX11
    xorg.libXcursor
    xorg.libXi
    xorg.libXrandr
    xorg.libxcb
  ];
in
rustPlatform.buildRustPackage {
  pname = "rabbitdown";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../assets
      ../examples
      ../packaging
      ../LICENSE
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [ "-p" "rabbitdown-app" ];
  # アプリの結合テストは gpui の test-support を追加でビルドするため、ここでは UI 非依存クレートのみ
  cargoTestFlags = [ "-p" "rabbitdown-core" "-p" "rabbitdown-plugin-api" ];

  nativeBuildInputs = [
    pkg-config
    cmake
    makeWrapper
  ];

  buildInputs = [
    wayland
    libxkbcommon
    vulkan-loader
    fontconfig
    freetype
    openssl
    zstd
    alsa-lib
    xorg.libX11
    xorg.libxcb
    xorg.libXi
    xorg.libXrandr
  ];

  postInstall = ''
    install -Dm644 packaging/linux/rabbitdown.desktop $out/share/applications/rabbitdown.desktop
    for s in 16 32 48 64 128 256 512; do
      install -Dm644 assets/icons/rabbitdown-$s.png $out/share/icons/hicolor/''${s}x''${s}/apps/rabbitdown.png
    done
  '';

  postFixup = ''
    wrapProgram $out/bin/rabbitdown \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
  '';

  meta = {
    description = "書いたその場で整形表示される高速な Markdown エディタ";
    mainProgram = "rabbitdown";
    platforms = lib.platforms.linux;
    license = lib.licenses.gpl3Only;
  };
}
