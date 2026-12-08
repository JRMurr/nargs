{
  # mkCli pkgs { name; file; inputs ? "auto"; evaluator ? "nix"; }
  mkCli = import ./lib/mkcli.nix;

  # Used by tests/cli.sh.
  mkCliTest = { name, file }: import ./lib/mkcli.nix (import <nixpkgs> { }) { inherit name file; };
}
