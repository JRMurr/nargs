# Flake: inputs come from flake.lock; pkgs defaults to an overlaid nixpkgs.
{
  inputs,
  self,
  command,
  callCommands,
  pkgs ? import inputs.nixpkgs {
    system = builtins.currentSystem;
    overlays = [ self.overlays.default ];
  },
  ...
}: {
  /** type: _wrapper :: Wrapper */
  _wrapper = { name, script, args, ... }: ''
    ${if args.announce or false then ''echo "running ${name}"'' else ""}
    exec ${script} "$@"
  '';

  nixpkgs = command "nixpkgs" { args.announce = true; } ''echo ${inputs.nixpkgs}'';
  pkgs-path = command "pkgs-path" { } ''echo ${toString pkgs.path}'';
  overlay = command "overlay" { } ''echo ${pkgs.nargsGreeting}'' // {
    ns = callCommands ./commands/overlay.nix { inherit pkgs; };
  };
  greeting = command "greeting" { } ''
    echo ${inputs.greeting.text}
    echo ${inputs.greeting.nixpkgsPath}
  '';
}
