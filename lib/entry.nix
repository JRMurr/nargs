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
    inherit (nargs) command namespace wrapper;
    pkgs = basePkgs;
    inherit callCommands;
  };

  # Like callPackage: `provided` fills declared args without defaults;
  # `overrides` fill any declared arg.
  call = def: overrides:
    let
      defArgs = builtins.functionArgs def;
      required = builtins.removeAttrs defArgs (builtins.filter (n: defArgs.${n}) (builtins.attrNames defArgs));
    in
    if builtins.isFunction def
    then def (builtins.intersectAttrs required provided // builtins.intersectAttrs defArgs overrides)
    else def;

  # A file (or function) of commands, as a namespace unless it is itself a command.
  callCommands = fileOrFn: overrides:
    let
      def = if builtins.isFunction fileOrFn then fileOrFn else import fileOrFn;
      result = call def overrides;
    in
    if nargs.isCommand result then result else nargs.namespace result;

  tree = call (import (root + "/" + file)) { };
in
{
  meta = nargs.meta tree;
  drvs = nargs.drvs tree;
}
