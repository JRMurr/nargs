# Deferred

- `lib/flake.nix` lock resolver is only tested with `path` inputs (absolute + relative, `follows`); github/git/`dir` inputs untested (need network).
- `self` lacks sourceInfo attrs (rev, lastModified, narHash).
- Plain mode evaluates all of nixpkgs for `pkgs` even when commands don't use it (`writeShellScript` needs it).
- CLI spawns `jq` once per argv word while resolving; fine for now.
- `tests/cli.sh` is not in `nix flake check` (needs a daemon).
- No property-based tests: argv → command path resolution could be fuzzed.
- TODO: runtime flag-parser helper, shell completions, `--help` from `args.help`.
