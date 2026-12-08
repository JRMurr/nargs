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

Only declared ones are passed.

- `command`: `command name args text`.
- `inputs`: flake inputs from the project's `flake.lock`, or `{}` without a flake.
- `pkgs`: `inputs.nixpkgs` if present; otherwise the nixpkgs `dev` was built with, unless `pkgs` has a default.

## mkCli options

| option      | default  | meaning                                                         |
|-------------|----------|-----------------------------------------------------------------|
| `name`      |          | CLI name                                                        |
| `file`      |          | commands file, relative to project root                         |
| `inputs`    | `"auto"` | `"flake"`, `"none"`, or `"auto"` (flake if `flake.nix` exists)  |
| `evaluator` | `"nix"`  | `"nix"` or `"iets"`; env `NARGS_EVALUATOR` overrides            |

Project root: `NARGS_ROOT`, else git toplevel, else nearest parent containing `file`.

[iets](https://github.com/numtide/iets) caches evaluation: a warm `dev greet` dropped from ~650 ms (nix) to ~60 ms.

## Tests

```sh
nix flake check   # tree/wrapper tests, sandboxed
tests/cli.sh      # CLI end to end; also runs with iets if on PATH
```
