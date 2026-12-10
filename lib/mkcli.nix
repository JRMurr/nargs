pkgs:
{
  name,
  # Commands file, relative to the project root.
  file,
  # Where flake inputs come from: "auto" | "flake" | "none".
  inputs ? "auto",
  # iets package; the flake's mkCli supplies it.
  iets ? null,
  # The nargs CLI binary; the flake's mkCli supplies it.
  cli,
  # "nix" | "iets". Overridable at runtime with NARGS_EVALUATOR.
  evaluator ? if iets != null then "iets" else "nix",
}:
let
  inputsModes = [ "auto" "flake" "none" ];
in
assert pkgs.lib.assertMsg (builtins.elem inputs inputsModes)
  "nargs: mkCli: inputs = ${builtins.toJSON inputs}; expected one of ${builtins.toJSON inputsModes}";
let
  inherit (pkgs) lib;
  esc = lib.escapeShellArg;

  # Same store path as pkgs.path (a "source" NAR) instead of a renamed copy, with context kept.
  nixpkgs = builtins.path { path = pkgs.path; name = "source"; };

  # Read by the nargs binary, which removes them before running a command.
  # git and nix come from the user's PATH so nix matches their daemon.
  settings = {
    NARGS_NAME = name;
    NARGS_LIB = "${./.}";
    NARGS_FILE = file;
    NARGS_INPUTS = inputs;
    NARGS_NIXPKGS = "${nixpkgs}";
    NARGS_DEFAULT_EVALUATOR = evaluator;
    NARGS_IETS = if iets != null then "${iets}/bin/iets" else "";
  };

  app = pkgs.writeShellScript name ''
    ${lib.concatLines (lib.mapAttrsToList (k: v: "export ${k}=${esc v}") settings)}
    exec ${lib.getExe cli} "$@"
  '';
in
pkgs.runCommand name { meta.mainProgram = name; } ''
  mkdir -p $out/bin $out/share/bash-completion/completions $out/share/zsh/site-functions $out/share/fish/vendor_completions.d
  cp ${app} $out/bin/${name}
  $out/bin/${name} __completions bash > $out/share/bash-completion/completions/${name}
  $out/bin/${name} __completions zsh > $out/share/zsh/site-functions/_${name}
  $out/bin/${name} __completions fish > $out/share/fish/vendor_completions.d/${name}.fish
''
