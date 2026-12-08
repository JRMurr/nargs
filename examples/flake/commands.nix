# Flake: inputs come from flake.lock; pkgs defaults to an overlaid nixpkgs.
{
  inputs,
  self,
  command,
  callCommands,
  wrapper,
  pkgs ? import inputs.nixpkgs {
    system = builtins.currentSystem;
    overlays = [ self.overlays.default ];
  },
  ...
}: {
  # `wrapper` is identity at runtime; it lets tix check the wrapper's type.
  _wrapper = wrapper ({ name, script, args, ... }: ''
    ${if args.announce or false then ''echo "running ${name}"'' else ""}
    exec ${script} "$@"
  '');

  nixpkgs = command "nixpkgs" { announce = true; } ''echo ${inputs.nixpkgs}'';
  pkgs-path = command "pkgs-path" { } ''echo ${toString pkgs.path}'';
  overlay = command "overlay" { } ''echo ${pkgs.nargsGreeting}'' // {
    ns = callCommands ./commands/overlay.nix { inherit pkgs; };
  };
  greeting = command "greeting" { } ''
    echo ${inputs.greeting.text}
    echo ${inputs.greeting.nixpkgsPath}
  '';
}
