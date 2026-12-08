# Flake: inputs come from flake.lock.
{ pkgs, inputs, command, ... }: {
  _wrapper = { name, script, args }: ''
    ${if args.announce or false then ''echo "running ${name}"'' else ""}
    exec ${script} "$@"
  '';

  nixpkgs = command "nixpkgs" { announce = true; } ''echo ${inputs.nixpkgs}'';
  pkgs-path = command "pkgs-path" { } ''echo ${toString pkgs.path}'';
}
