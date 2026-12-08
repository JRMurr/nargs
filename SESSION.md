# Deferred

- `lib/flake.nix` lock resolver is only tested with `path` inputs (absolute + relative, `follows`); github/git/`dir` inputs untested (need network).
- `self` lacks sourceInfo attrs (rev, lastModified, narHash).
- Plain mode evaluates all of nixpkgs for `pkgs` even when commands don't use it (`writeShellScript` needs it).
- CLI spawns `jq` once per argv word while resolving; fine for now.
- `tests/cli.sh` is not in `nix flake check` (needs a daemon).
- No property-based tests: argv → command path resolution could be fuzzed.
- TODO: runtime flag-parser helper, `--help`, namespace descriptions.
- zsh completion is only tested with `_describe` stubbed; never run in a real zsh session. No direnv auto-load for zsh (fish has fish-completion-sync, bash uses XDG_DATA_DIRS).
- nix evaluator costs ~1.3s per run in tix (two evals: `info` then build). Single eval would help non-flake users without iets.
- On this machine `nix`/`nix-build` are the iets wrapper, so `tests/cli.sh`'s "nix" suite may not exercise real nix.
- tix accepts extra fields against a closed stub record (`command "a" { descrption = "x"; }` passes), so typos in `CommandOpts` are only caught by the eval-time check.
