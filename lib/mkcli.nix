pkgs:
{
  name,
  # Commands file, relative to the project root.
  file,
  # Where flake inputs come from: "auto" | "flake" | "none".
  inputs ? "auto",
  # iets package; the flake's mkCli supplies it.
  iets ? null,
  # "nix" | "iets". Overridable at runtime with NARGS_EVALUATOR.
  evaluator ? if iets != null then "iets" else "nix",
}:
let
  esc = pkgs.lib.escapeShellArg;

  # Same store path as pkgs.path (a "source" NAR) instead of a renamed copy, with context kept.
  nixpkgs = builtins.path { path = pkgs.path; name = "source"; };
in
pkgs.writeShellApplication {
  inherit name;
  # git and nix come from the user's PATH so nix matches their daemon.
  runtimeInputs = [ pkgs.jq ] ++ pkgs.lib.optional (iets != null) iets;
  text = ''
    NARGS_NAME=${esc name}
    NARGS_LIB=${./.}
    NARGS_FILE=${esc file}
    NARGS_INPUTS=${esc inputs}
    NARGS_NIXPKGS=${nixpkgs}
    NARGS_DEFAULT_EVALUATOR=${esc evaluator}
  '' + builtins.readFile ./cli.sh;
}
