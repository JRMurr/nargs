{
  # mkCli pkgs { name; file; inputs ? "auto"; iets ? null; evaluator ? (iets if given, else nix); }
  mkCli = import ./lib/mkcli.nix;
}
