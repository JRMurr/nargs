# Body of the generated CLI; mkcli.nix prepends the NARGS_* settings.

evaluator=${NARGS_EVALUATOR:-$NARGS_DEFAULT_EVALUATOR}

EXIT_USAGE=2

die() { echo "$NARGS_NAME: $*" >&2; exit 1; }

find_root() {
  if [[ -n ${NARGS_ROOT:-} ]]; then
    echo "$NARGS_ROOT"
    return
  fi

  if git rev-parse --show-toplevel 2>/dev/null; then
    return
  fi

  local dir=$PWD
  while [[ $dir != / ]]; do
    if [[ -e $dir/$NARGS_FILE ]]; then
      echo "$dir"
      return
    fi
    dir=$(dirname "$dir")
  done

  die "no $NARGS_FILE found"
}

# Evaluates an attr of entry.nix to JSON.
nargs_eval() {
  case $evaluator in
    nix) nix eval --quiet --impure --json --file "${entry[@]}" "$1" ;;
    iets) iets eval --impure --json "${entry[@]}" -A "$1" ;;
    *) die "unknown evaluator: $evaluator" ;;
  esac
}

# Builds an attr path of entry.nix and prints the out path.
nargs_build() {
  case $evaluator in
    nix) nix-build --quiet --no-out-link "${entry[@]}" -A "$1" ;;
    # Without -o, iets links nothing: the same as --no-out-link.
    iets) iets build --impure "${entry[@]}" -A "$1" ;;
    *) die "unknown evaluator: $evaluator" ;;
  esac
}

root=$(find_root)
entry=(
  "$NARGS_LIB/entry.nix"
  --argstr root "$root"
  --argstr file "$NARGS_FILE"
  --argstr inputs "$NARGS_INPUTS"
  --argstr nixpkgs "$NARGS_NIXPKGS"
)

# Prints the runnable command paths under a meta node, prefixed by $prefix,
# with descriptions aligned after the widest path.
list_commands() {
  jq -r --arg prefix "$prefix" '
    def cmds(p): .children | to_entries[] | (p + [.key]) as $q
      | (if .value.runnable then { path: ($q | join(" ")), description: .value.description } else empty end),
        (.value | cmds($q));
    [cmds(if $prefix == "" then [] else [$prefix] end)] | sort_by(.path)
    | (map(.path | length) | max // 0) as $width
    | .[]
    | if .description == "" then .path
      else .path + (" " * ($width - (.path | length) + 2)) + .description end
  ' <<<"$node"
}

# Longest prefix of argv that names a command or namespace.
node=$(nargs_eval meta)
attr=drvs
prefix=""
while (($#)); do
  child=$(jq -c --arg w "$1" '.children[$w] // empty' <<<"$node")
  [[ -n $child ]] || break
  node=$child
  attr+=".$(jq -n --arg w "$1" '$w')"
  prefix+="${prefix:+ }$1"
  shift
done

if [[ $(jq -r '.runnable' <<<"$node") != true ]]; then
  if (($# == 0)); then
    list_commands
    exit 0
  fi

  echo "$NARGS_NAME: unknown command: ${prefix:+$prefix }$1" >&2
  list_commands >&2
  exit "$EXIT_USAGE"
fi

out=$(nargs_build "$attr")
exec "$out" "$@"
