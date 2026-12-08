# nargs

Define commands as a Nix attrset; a small CLI evaluates and builds only the one you run.
`commands.nix` is read at runtime, so edits need no shell reload.

```nix
# commands.nix
{ pkgs, inputs, command, ... }: {
  # Optional. args = the attrset given to `command`; runtime args are "$@".
  _wrapper = { name, script, args }:
    if args.sandbox or false
    then ''exec ${pkgs.bubblewrap}/bin/bwrap --dev-bind / / ${script} "$@"''
    else ''exec ${script} "$@"'';

  deploy = command "deploy" { sandbox = true; } ''echo "deploying $1"'';

  db = command "db" { } ''echo db'' // {
    migrate = command "migrate" { } ''echo "migrating $*"'';
  };
}
```

```nix
# shell: flake (nargs.lib.mkCli) or not (import nargs {}).mkCli
packages = [ (nargs.lib.mkCli pkgs { name = "dev"; file = "commands.nix"; }) ];
```

```console
$ dev
db
db migrate
deploy
$ dev db migrate --all
migrating --all
```

## Arguments to commands.nix

Supplied only when declared without a default.

- `command`: `command name args text`.
- `inputs`: flake inputs, read from the project's `flake.lock` at runtime. Without a flake: `{}`.
- `self`: the project flake's outputs. Only for flake projects. The project is not copied unless you interpolate `${self}`.
- `pkgs`: `inputs.nixpkgs` if present, otherwise the nixpkgs `dev` was built with.

To use your own pkgs, give `pkgs` a default; it can reference other args:

```nix
{ inputs, self, command, pkgs ? import inputs.nixpkgs {
    system = builtins.currentSystem;
    overlays = [ self.overlays.default ];
  }, ... }:
```

## mkCli options

| option      | default  | meaning                                                         |
|-------------|----------|-----------------------------------------------------------------|
| `name`      |          | CLI name                                                        |
| `file`      |          | commands file, relative to project root                         |
| `inputs`    | `"auto"` | `"flake"`, `"none"`, or `"auto"` (flake if `flake.nix` exists)  |
| `iets`      | flake: bundled; else `null` | iets package to bake in                          |
| `evaluator` | `"iets"` if `iets` set, else `"nix"` | env `NARGS_EVALUATOR` overrides        |

Project root: `NARGS_ROOT`, else git toplevel, else nearest parent containing `file`.

[iets](https://github.com/numtide/iets) caches evaluation: a warm `dev greet` takes ~60 ms vs ~650 ms with nix.
The flake bundles it. Add `https://cache.numtide.com` as a substituter or iets builds from source;
don't make `iets` follow your nixpkgs, which also forces a source build. `NARGS_EVALUATOR=nix` if iets misbehaves.

## Tests

```sh
nix flake check   # tree/wrapper tests, sandboxed
tests/cli.sh      # CLI end to end; also runs with iets if on PATH
```
