# Evaluated by the CLI at runtime. All args are strings.
# `path`: JSON list of keys to the command `drv` builds.
# `cli`: the nargs binary, which commands with flags call.
{ root, file, inputs ? "auto", nixpkgs, cli, path ? "[]" }:
let
  useFlake = inputs == "flake" || (inputs == "auto" && builtins.pathExists (root + "/flake.nix"));
  flake = if useFlake then import ./flake.nix { inherit root; } else { inputs = { }; };

  # A `flake = false` nixpkgs input has no legacyPackages.
  basePkgs =
    if flake.inputs ? nixpkgs.legacyPackages
    then flake.inputs.nixpkgs.legacyPackages.${builtins.currentSystem}
    else import (flake.inputs.nixpkgs or nixpkgs) { };

  nargs = import ./tree.nix { pkgs = basePkgs; inherit cli; };

  # Supplied only when declared without a default, so a default such as an
  # overlaid `pkgs` wins. `self` exists only for flakes.
  provided = flake // {
    inherit (nargs) command namespace;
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
  drv = (builtins.foldl' (node: key: node.${key}) (nargs.drvs tree) (builtins.fromJSON path))._drv;
}
