# Evaluated by the CLI at runtime. All args are strings.
{ root, file, inputs ? "auto", nixpkgs }:
let
  useFlake = inputs == "flake" || (inputs == "auto" && builtins.pathExists (root + "/flake.nix"));
  flake = if useFlake then import ./flake.nix { inherit root; } else { inputs = { }; };

  basePkgs =
    if flake.inputs ? nixpkgs
    then flake.inputs.nixpkgs.legacyPackages.${builtins.currentSystem}
    else import nixpkgs { };

  nargs = import ./tree.nix { pkgs = basePkgs; };

  # Supplied only when declared without a default, so a default such as an
  # overlaid `pkgs` wins. `self` exists only for flakes.
  provided = flake // {
    inherit (nargs) command;
    pkgs = basePkgs;
  };

  def = import (root + "/" + file);
  defArgs = builtins.functionArgs def;
  required = builtins.removeAttrs defArgs (builtins.filter (n: defArgs.${n}) (builtins.attrNames defArgs));

  tree = if builtins.isFunction def then def (builtins.intersectAttrs required provided) else def;
in
{
  info = {
    meta = nargs.meta tree;
    commands = nargs.commandList tree;
  };
  drvs = nargs.drvs tree;
}
