# nargs

Define commands as a Nix attrset; a small CLI evaluates and builds only the one you run.
`commands.nix` is read at runtime, so edits need no shell reload.

```nix
# commands.nix
{ pkgs, inputs, command, ... }: {
  # Optional. `args` = the `args` given to `command`; runtime args are "$@".
  _wrapper = { name, script, args, ... }:
    if args.sandbox or false
    then ''exec ${pkgs.bubblewrap}/bin/bwrap --dev-bind / / ${script} "$@"''
    else ''exec ${script} "$@"'';

  deploy = command "deploy" { args.sandbox = true; } ''echo "deploying $1"'';

  db = command "db" { description = "database tools"; } ''echo db'' // {
    migrate = command "migrate" { } ''echo "migrating $*"'';
  };
}
```

```nix
# shell: flake (nargs.lib.mkCli) or not ((import nargs).mkCli)
packages = [ (nargs.lib.mkCli pkgs { name = "dev"; file = "commands.nix"; }) ];
```

```console
$ dev
db          database tools
db migrate
deploy
$ dev db migrate --all
migrating --all
```

## Namespaces

```nix
# commands.nix
{ pkgs, command, namespace, callCommands, ... }: {
  # Calls the file like commands.nix (declared args), plus overrides.
  db = callCommands ./commands/db.nix { inherit pkgs; };

  tools = namespace {
    _description = "linters";
    lint = command "lint" { } ''echo lint'';
  };
}

# commands/db.nix
{ pkgs, command, ... }: {
  _description = "database tools";
  migrate = command "migrate" { } ''${pkgs.sqlite}/bin/sqlite3 db.sqlite < migrate.sql'';
}
```

`dev db migrate` runs a command; `dev db` lists the namespace. Plain attrsets are not walked:
mark them with `namespace` (or use `callCommands`). A file that returns a `command` stays runnable.
`_description` on a namespace, a commands file or the root is shown by listing and completion.

## Flags

Declare flags in `opts.flags` and write the text as a function of their values. The CLI parses
them before the command runs; `"$@"` holds the remaining args.

```nix
deploy = command "deploy" {
  flags = {
    env = { short = "e"; description = "target"; default = "staging"; };  # string: last one wins
    dry-run = { short = "n"; type = "bool"; };                             # false unless given
    tag = { type = "list"; };                                              # repeatable
  };
} ({ flags, ... }: ''
  if ${flags.dry-run}; then echo "would deploy"; fi
  deploy --env ${flags.env} --tags ${flags.tag} "$@"
'');
```

```console
$ dev deploy web -n --tag a --tag b -e prod
```

`${flags.x}` is a quoted shell word (a list: its words). Inside a double-quoted shell string, use
the variable name instead; in a `''` string: `"to ''${${flags.env.var}}"`. Flags go anywhere in argv; `--` ends them.
A flag that takes a value takes the next word, even `-5` (as getopt); `-e=x` means `x`. An unknown
flag or a missing value exits `2`. Flags with plain string text fail
to build; commands without flags get argv untouched. Values reach wrappers and text through the
environment: a wrapper that clears it (`env -i`, `sudo`) loses them.

## Help

`-h` or `--help` prints help without building anything: after a command (anywhere before `--`),
its description, usage, flags and subcommands; after a namespace, its description and listing.
Both names are reserved for flags. To pass one to a command, put it after `--`.

## Wrappers

`_wrapper` may sit on any node (root, namespace or command) and applies to that subtree.
It receives `{ name, script, args, flags, parent }` and returns bash text; `script` is the next layer in.
`flags` holds the command's flag values (`{}` without flags); `"$@"` is then only the positionals.
A nested wrapper replaces the outer one; call `parent text` to run inside it instead.

```nix
{
  _wrapper = { script, ... }: ''export RUST_LOG=info; exec ${script} "$@"'';

  stubs = namespace {
    # Extend: root runs first (RUST_LOG set), then bwrap.
    _wrapper = { script, parent, ... }: parent ''
      exec ${pkgs.bubblewrap}/bin/bwrap --dev-bind / / ${script} "$@"
    '';
    nixos = command "nixos" { } ''...'';
  };

  docs = namespace {
    # Override: root wrapper skipped.
    _wrapper = { script, ... }: ''exec ${script} "$@"'';
    serve = command "serve" { } ''...'';
  };
}
```

Wrappers see the command's flags:

```nix
deploy = command "deploy" { flags.env.default = "staging"; } ({ flags, ... }: ''...'') // {
  _wrapper = { script, flags, ... }: ''
    if [ ${flags.env} = prod ]; then
      read -rp "deploy to prod? [y/N] " ok
      [ "$ok" = y ] || exit 1
    fi
    exec ${script} "$@"
  '';
};
```

## Arguments to commands.nix

Supplied only when declared without a default.

- `command`: `command name opts text`. `opts`: `description` (shown by `dev`), `args` (given to wrappers),
  `flags` (see above). Other keys are an error. `text`: bash, or `{ flags, ... }: bash`.
- `namespace`, `callCommands`: see above.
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

## Types (tix)

[`nargs.tix`](nargs.tix) types commands files for [tix](https://github.com/JRMurr/tix):

```sh
nix build github:JRMurr/nargs#tix-stubs -o .nargs.tix   # gitignore it
```

```toml
# tix.toml
[context.nargs]
includes = ["commands.nix", "commands/**/*.nix"]
stubs = ["./.nargs.tix"]
```

`command`, `namespace`, `callCommands`, `pkgs`, `inputs` and `self` are then typed. Annotate
`_wrapper` to check it:

```nix
/** type: _wrapper :: Wrapper */
_wrapper = { script, parent, ... }: parent ''exec ${script} "$@"'';
```

## Completions

The package ships bash, zsh and fish completions under `share/`. Each TAB asks `dev`
for candidates, so they follow edits to the commands file.

Put the CLI in `mkShell`'s `packages` (not `buildInputs`): only then is its `share/` added
to `XDG_DATA_DIRS`, which direnv exports on `cd`.

- bash: bash-completion loads from `XDG_DATA_DIRS` at TAB time. Nothing else needed.
- fish: reads its completion path at startup; the
  [fish-completion-sync](https://github.com/pfgray/fish-completion-sync) plugin updates it
  when `XDG_DATA_DIRS` changes.
- zsh, or without direnv: install the script once. It calls `dev` from `PATH`, so one copy
  covers every project:

```sh
dev __completions zsh > ~/.zfunc/_dev   # a directory on your fpath
```

## mkCli options

| option      | default  | meaning                                                         |
|-------------|----------|-----------------------------------------------------------------|
| `name`      |          | CLI name                                                        |
| `file`      |          | commands file, relative to project root                         |
| `inputs`    | `"auto"` | `"flake"`, `"none"`, or `"auto"` (flake if `flake.nix` exists)  |
| `iets`      | bundled  | iets package to bake in; `null` for none                        |
| `evaluator` | `"iets"` if `iets` set, else `"nix"` | env `NARGS_EVALUATOR` overrides        |

Project root: `NARGS_ROOT`, else git toplevel if it contains `file`, else nearest parent containing `file`.

Exit codes: the command's own; `2` for an unknown command; `125` when nargs fails before running it
(eval, build, invalid `opts`). A command that exits `125` itself is indistinguishable.

Reserved keys, never commands: `_nargs`, `_nargsNamespace`, `_wrapper`, `_description`, `_drv`. Top-level `__complete`, `__completions` and `__parse` are taken by the CLI.

[iets](https://github.com/numtide/iets) caches evaluation: a warm `dev greet` takes ~60 ms vs ~650 ms with nix.
The flake bundles it. Add `https://cache.numtide.com` as a substituter or iets builds from source;
don't make `iets` follow your nixpkgs, which also forces a source build. `NARGS_EVALUATOR=nix` if iets misbehaves.

## Tests

The dev shell (`nix develop ./dev`, or direnv via `.envrc`) has tix, the Rust toolchain
(`rust-toolchain.toml`) and a `dev` CLI built with nargs from this checkout (`dev/commands.nix`).
`./dev` only adds tix, which stays out of consumers' locks; `nix develop` is the shell without it.

```sh
dev check                 # tree, mkCli and CLI tests, rustfmt, clippy; sandboxed (nix flake check)
dev types                 # tix check
dev test                  # everything: flake check, tests/cli.sh (CLI end to end) and the
                          # property tests (crates/pbt, hegel: random trees vs a model), in
                          # bubblewrap against the host nix daemon. Linux. Args go to each property:
dev test --test-cases 1000
dev test prop resolves-nix --test-cases 50   # one property via cargo
```

Without the shell: `nix flake check`, `nix flake check ./dev`, `nix run .#test -- ARGS`.
