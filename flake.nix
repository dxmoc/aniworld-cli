{
  description = "Stream anime from aniworld.to in your terminal with mpv";

  inputs.nixpkgs.url = "https://flakehub.com/f/NixOS/nixpkgs/0.1"; # unstable Nixpkgs

  outputs =
    { self, ... }@inputs:

    let
      inherit (inputs.nixpkgs) lib;

      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];

      forEachSupportedSystem =
        f:
        lib.genAttrs supportedSystems (
          system:
          f {
            inherit system;
            pkgs = import inputs.nixpkgs { inherit system; };
          }
        );

      # Single source of truth for the version: Cargo.toml.
      cargoToml = lib.importTOML ./Cargo.toml;
    in
    {
      packages = forEachSupportedSystem (
        { pkgs, system }:
        let
          aniworld-cli = pkgs.rustPlatform.buildRustPackage {
            pname = cargoToml.package.name;
            inherit (cargoToml.package) version;
            src = ./.;
            cargoLock.lockFile = ./Cargo.lock;

            buildInputs = [ pkgs.aws-lc ];

            # mpv and fzf are run as programs, so they go on its PATH.
            nativeBuildInputs = [
              pkgs.makeWrapper
              pkgs.pkg-config
            ];
            postInstall = ''
              wrapProgram $out/bin/aniworld-cli \
                --suffix PATH : ${
                  lib.makeBinPath [
                    pkgs.mpv
                    pkgs.fzf
                  ]
                }
            '';

            meta.mainProgram = "aniworld-cli";
          };
        in
        {
          inherit aniworld-cli;
          default = aniworld-cli;
        }
      );

      apps = forEachSupportedSystem (
        { pkgs, system }:
        {
          aniworld-cli = {
            type = "app";
            program = "${self.packages.${system}.aniworld-cli}/bin/aniworld-cli";
          };
          default = self.apps.${system}.aniworld-cli;
        }
      );

      devShells = forEachSupportedSystem (
        { pkgs, system }:
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              rustc
              clippy
              rustfmt
              self.formatter.${system}
            ];
          };
        }
      );

      formatter = forEachSupportedSystem ({ pkgs, ... }: pkgs.nixfmt);
    };
}
