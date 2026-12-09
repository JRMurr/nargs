# Dev-only tooling, kept out of the main flake so consumers' locks stay small.
#   nix develop ./dev
#   nix flake check ./dev
#   nix run ./dev#test    every suite, against the host nix daemon (Linux)
{
  inputs.nargs.url = "path:..";
  inputs.nixpkgs.follows = "nargs/nixpkgs";
  inputs.tix.url = "github:JRMurr/tix";
  inputs.tix.inputs.nixpkgs.follows = "nixpkgs";
  inputs.crane.url = "github:ipetkov/crane";

  outputs = { nargs, nixpkgs, tix, crane, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      tixFor = pkgs: tix.packages.${pkgs.stdenv.hostPlatform.system}.default;
    in
    {
      checks = forAll (pkgs: {
        types = pkgs.runCommand "nargs-types" { nativeBuildInputs = [ (tixFor pkgs) ]; } ''
          cp -r ${nargs} src && chmod -R u+w src && cd src
          tix check
          touch $out
        '';
      });

      apps = nixpkgs.lib.genAttrs (builtins.filter (nixpkgs.lib.hasSuffix "-linux") systems) (system: {
        test = {
          type = "app";
          program = nixpkgs.lib.getExe (import ./test.nix {
            pkgs = nixpkgs.legacyPackages.${system};
            inherit nixpkgs nargs;
            craneLib = crane.mkLib nixpkgs.legacyPackages.${system};
          });
        };
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = [
            (tixFor pkgs)
            pkgs.jq
            pkgs.cargo
            pkgs.rustc
            # Contributor CLI from this checkout; reload the shell after editing lib/.
            (nargs.lib.mkCli pkgs { name = "dev"; file = "dev/commands.nix"; inputs = "none"; })
          ];
        };
      });
    };
}
