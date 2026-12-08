# Deferred

- Flake mode with the `nix` evaluator: `builtins.getFlake root` copies the whole repo to the store every run (slow on big repos). Consider reading `flake.lock` flake-compat style.
- Plain mode evaluates all of nixpkgs for `pkgs` even when commands don't use it (`writeShellScript` needs it).
- CLI spawns `jq` once per argv word while resolving; fine for now.
- `tests/cli.sh` is not in `nix flake check` (needs a daemon).
- No property-based tests: argv → command path resolution could be fuzzed.
- TODO: runtime flag-parser helper, shell completions, `--help` from `args.help`.
