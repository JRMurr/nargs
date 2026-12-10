# Contributor commands: `dev` in the dev shell (`nix develop`, or direnv).
{ command, ... }: {
  # Commands run in the caller's cwd; these all need the repo root.
  /** type: _wrapper :: Wrapper */
  _wrapper = { script, ... }: ''
    cd "$(git rev-parse --show-toplevel)"
    exec ${script} "$@"
  '';

  check = command "check" { description = "tree, mkCli and CLI tests, rustfmt, clippy; sandboxed (nix flake check)"; }
    "nix flake check";

  types = command "types" { description = "tix check (dev flake)"; }
    "nix flake check ./dev";

  test = command "test" { description = "every suite in bubblewrap; args go to each property"; }
    ''nix run .#test -- "$@"'' // {
    prop = command "prop" { description = "one property via cargo: <name> [hegel args]"; } ''
      property=''${1:?usage: dev test prop <resolves-nix|resolves-iets|completes-nix|completes-iets|parses-nix|parses-iets> [hegel args]}
      shift
      cargo run --manifest-path crates/pbt/Cargo.toml --bin "$property" -- "$@"
    '';
  };
}
