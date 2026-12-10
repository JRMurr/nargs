# No flake: pkgs comes from the nixpkgs `dev` was built with.
{ pkgs, command, namespace, callCommands, ... }: {
  greet = command "greet" { description = "say hello"; } ''echo "hello ''${1:-world}"'' // {
    loud = command "loud" { } ''echo "HELLO $*"'';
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
