# Gets the same args as commands.nix, plus callCommands' overrides.
{ command, greeting, ... }: {
  _description = "greeting tools";
  hello = command "hello" { } ''echo ${greeting}'';
}
