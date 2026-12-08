# Gets the same args as commands.nix, plus callCommands' overrides.
{ command, greeting, ... }: {
  hello = command "hello" { } ''echo ${greeting}'';
}
