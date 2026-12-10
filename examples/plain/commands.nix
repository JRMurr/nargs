# No flake: pkgs comes from the nixpkgs `dev` was built with.
{ pkgs, command, namespace, callCommands, ... }: {
  greet = command "greet" { description = "say hello"; } ''echo "hello ''${1:-world}"'' // {
    loud = command "loud" { } ''echo "HELLO $*"'';
  };

  # Flags are parsed before the text runs; "$@" holds the rest. Inside a
  # double-quoted string, use the variable name (`.var`), not the quoted word.
  deploy = command "deploy" {
    description = "deploy a service";
    flags = {
      env = { short = "e"; description = "target environment"; default = "staging"; };
      dry-run = { short = "n"; type = "bool"; };
    };
  } ({ flags, ... }: ''
    if ${flags.dry-run}; then echo -n "would deploy"; else echo -n "deploying"; fi
    echo " $* to ''${${flags.env.var}}"
  '') // {
    # Wrappers get the flags too; "$@" is only the positionals.
    _wrapper = { script, flags, ... }: ''
      echo "target:" ${flags.env} >&2
      exec ${script} "$@"
    '';
  };

  # Never evaluated unless run: only the requested command is built.
  broken = command "broken" { } (throw "broken command evaluated");

  tools = callCommands ./commands/tools.nix { greeting = "yo"; };

  misc = namespace {
    _description = "odds and ends";
    echo = command "echo" { description = "print args"; } ''echo "$@"'';
  };

  nixpkgs = command "nixpkgs" { } ''echo ${toString pkgs.path}'';
}
