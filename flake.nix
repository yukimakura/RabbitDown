{
  description = "RabbitDown - 書いたその場で整形表示される高速な Markdown エディタ";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: rec {
        rabbitdown = pkgs.callPackage ./nix/package.nix { };
        default = rabbitdown;
      });

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.system}.default}/bin/rabbitdown";
        };
      });

      overlays.default = final: _prev: {
        rabbitdown = final.callPackage ./nix/package.nix { };
      };
    };
}
