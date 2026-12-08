# Deferred

- `lib/flake.nix` lock resolver is only tested with `path` inputs (absolute + relative, `follows`); github/git/`dir` inputs untested (need network).
- `self` lacks sourceInfo attrs (rev, lastModified, narHash).
- Plain mode evaluates all of nixpkgs for `pkgs` even when commands don't use it (`writeShellScript` needs it).
- CLI spawns `jq` once per argv word while resolving; fine for now.
- `tests/cli.sh` is not in `nix flake check` (needs a daemon).
- No property-based tests: argv → command path resolution could be fuzzed.
- TODO: runtime flag-parser helper, shell completions, `--help` from `args.help`.
- nix evaluator costs ~1.3s per run in tix (two evals: `info` then build). Single eval would help non-flake users without iets.
- Command listing has no descriptions (justfile had doc comments); `args.help` would fix.
- tix gaps hit while typing nargs (belong in tix):
  - Doc-comment annotations on attrset fields (`# type: _wrapper :: T` / `/** */`) are ignored; only let bindings take them.
  - Annotating with a function alias (`w :: Wrapper`, `type Wrapper = A -> B`) gives E009 "arity 0"; alias isn't expanded for arity.
  - Annotated let-bound lambda with attrset pattern isn't verified: type shows `(inferred) | (annotation)`, bad bodies pass. Workaround: typed identity helper (`wrapper`).
  - No narrowing through user predicates (`isCommand v = ... v ? _nargs`); had to inline `node ? _nargs`.
  - `[context.*] includes` don't make `tix check` check files; only `[project] includes` does. Surprising.
