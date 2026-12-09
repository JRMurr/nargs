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
  inputsModes = [ "auto" "flake" "none" ];
in
assert pkgs.lib.assertMsg (builtins.elem inputs inputsModes)
  "nargs: mkCli: inputs = ${builtins.toJSON inputs}; expected one of ${builtins.toJSON inputsModes}";
let
  esc = pkgs.lib.escapeShellArg;

  # Same store path as pkgs.path (a "source" NAR) instead of a renamed copy, with context kept.
  nixpkgs = builtins.path { path = pkgs.path; name = "source"; };

  app = pkgs.writeShellApplication {
    inherit name;
    # git and nix come from the user's PATH so nix matches their daemon.
    runtimeInputs = [ pkgs.jq pkgs.coreutils pkgs.gnused ] ++ pkgs.lib.optional (iets != null) iets;
    text = ''
      NARGS_NAME=${esc name}
      NARGS_LIB=${./.}
      NARGS_FILE=${esc file}
      NARGS_INPUTS=${esc inputs}
      NARGS_NIXPKGS=${nixpkgs}
      NARGS_DEFAULT_EVALUATOR=${esc evaluator}
    '' + builtins.readFile ./cli.sh;
  };
in
pkgs.runCommand name { meta.mainProgram = name; } ''
  mkdir -p $out/bin $out/share/bash-completion/completions $out/share/zsh/site-functions $out/share/fish/vendor_completions.d
  cp ${app}/bin/${name} $out/bin/${name}
  $out/bin/${name} __completions bash > $out/share/bash-completion/completions/${name}
  $out/bin/${name} __completions zsh > $out/share/zsh/site-functions/_${name}
  $out/bin/${name} __completions fish > $out/share/fish/vendor_completions.d/${name}.fish
''
