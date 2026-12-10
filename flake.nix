{
  description = "nargs: lazily built Nix command trees behind a small CLI";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  # Not following nixpkgs keeps cache.numtide.com hits; following means building iets from source.
  inputs.iets.url = "github:numtide/iets";
  # Build the CLI binary.
  inputs.crane.url = "github:ipetkov/crane";
  inputs.rust-overlay.url = "github:oxalica/rust-overlay";
  inputs.rust-overlay.inputs.nixpkgs.follows = "nixpkgs";

  outputs = { self, nixpkgs, iets, crane, rust-overlay, ... }:
    let
      inherit (nixpkgs) lib;
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAll = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      cliFor = pkgs: import ./crates/cli { inherit pkgs crane rust-overlay; };
    in
    {
      lib.mkCli = pkgs: args:
        import ./lib/mkcli.nix pkgs ({ cli = (cliFor pkgs).package; iets = iets.packages.${pkgs.stdenv.hostPlatform.system}.default; } // args);

      # tix stubs for commands files: `nix build github:JRMurr/nargs#tix-stubs -o .nargs.tix`.
      packages = forAll (pkgs: {
        tix-stubs = pkgs.writeText "nargs.tix" (builtins.readFile ./nargs.tix);
      });

      checks = forAll (pkgs: {
        # The CLI binary, its unit tests, and workspace lints.
        cli = (cliFor pkgs).package;
        cli-tests = (cliFor pkgs).tests;
        inherit (cliFor pkgs) clippy fmt;
        tree = import ./tests/tree.nix { inherit pkgs; cli = lib.getExe (cliFor pkgs).package; };
        mkcli = import ./tests/mkcli.nix { inherit pkgs; inherit (self.lib) mkCli; };
      });

      # Every suite against the host nix daemon, which flake checks can't reach (Linux).
      #   nix run .#test -- ARGS    ARGS go to each property
      apps = lib.genAttrs (builtins.filter (lib.hasSuffix "-linux") systems) (system: {
        test = {
          type = "app";
          program = lib.getExe (import ./tests/run.nix {
            pkgs = nixpkgs.legacyPackages.${system};
            nargs = self;
            inherit nixpkgs;
            inherit (cliFor nixpkgs.legacyPackages.${system}) craneLib;
          });
        };
      });

      # tix lives in ./dev's shell, which extends this one.
      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = [
            pkgs.jq
            ((cliFor pkgs).toolchain.override { extensions = [ "rust-src" "rust-analyzer" ]; })
            # Contributor CLI from this checkout; reload the shell after editing lib/ or crates/cli.
            (self.lib.mkCli pkgs { name = "dev"; file = "dev/commands.nix"; inputs = "none"; })
          ];
        };
      });
    };
}
