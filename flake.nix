{
  description = "nargs: lazily built Nix command trees behind a small CLI";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  # Not following nixpkgs keeps cache.numtide.com hits; following means building iets from source.
  inputs.iets.url = "github:numtide/iets";

  outputs = { nixpkgs, iets, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      lib.mkCli = pkgs: args:
        (import ./default.nix).mkCli pkgs ({ iets = iets.packages.${pkgs.stdenv.hostPlatform.system}.default; } // args);

      # tix stubs for commands files: `nix build github:JRMurr/nargs#tix-stubs -o .nargs.tix`.
      packages = forAll (pkgs: {
        tix-stubs = pkgs.writeText "nargs.tix" (builtins.readFile ./nargs.tix);
      });

      checks = forAll (pkgs: {
        tree = import ./tests/tree.nix { inherit pkgs; };
        mkcli = import ./tests/mkcli.nix { inherit pkgs; };
      });
    };
}
