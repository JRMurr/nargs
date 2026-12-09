# Dev-only tooling, kept out of the main flake so consumers' locks stay small.
#   nix develop ./dev
#   nix flake check ./dev
{
  inputs.nargs.url = "path:..";
  inputs.nixpkgs.follows = "nargs/nixpkgs";
  inputs.tix.url = "github:JRMurr/tix";
  inputs.tix.inputs.nixpkgs.follows = "nixpkgs";

  outputs = { nargs, nixpkgs, tix, ... }:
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

      devShells = forAll (pkgs: {
        default = pkgs.mkShell { packages = [ (tixFor pkgs) pkgs.jq pkgs.cargo pkgs.rustc ]; };
      });
    };
}
