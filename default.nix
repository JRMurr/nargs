# Without flakes: the flake's outputs, inputs from flake.lock (flake-compat style).
#   (import nargs).mkCli pkgs { name; file; inputs ? "auto"; evaluator ? "iets"; }
let
  flake = (import ./lib/flake.nix { root = toString ./.; }).self;
in
flake // { inherit (flake.lib) mkCli; }
