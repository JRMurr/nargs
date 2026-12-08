# Evaluated by the CLI at runtime. All args are strings.
{ root, file, inputs ? "auto", nixpkgs }:
let
  useFlake = inputs == "flake" || (inputs == "auto" && builtins.pathExists (root + "/flake.nix"));
  flakeInputs = if useFlake then (builtins.getFlake root).inputs else { };

  basePkgs =
    if flakeInputs ? nixpkgs
    then flakeInputs.nixpkgs.legacyPackages.${builtins.currentSystem}
    else import nixpkgs { };

  nargs = import ./tree.nix { pkgs = basePkgs; };

  # Supplied whenever declared.
  provided = {
    inherit (nargs) command;
    inputs = flakeInputs;
  } // (if flakeInputs ? nixpkgs then { pkgs = basePkgs; } else { });

  # Supplied only when declared without a default.
  fallback = { pkgs = basePkgs; };

  def = import (root + "/" + file);
  defArgs = builtins.functionArgs def;
  required = builtins.removeAttrs defArgs (builtins.filter (n: defArgs.${n}) (builtins.attrNames defArgs));

  tree =
    if builtins.isFunction def
    then def (builtins.intersectAttrs required fallback // builtins.intersectAttrs defArgs provided)
    else def;
in
{
  info = {
    meta = nargs.meta tree;
    commands = nargs.commandList tree;
  };
  drvs = nargs.drvs tree;
}
