# pkgs is passed explicitly so this file shares the overlaid pkgs.
{ command, pkgs, ... }: {
  greeting = command "greeting" { } ''echo ${pkgs.nargsGreeting}'';
}
