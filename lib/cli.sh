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

info=$(nargs_eval info)
list_commands() { jq -r '.commands[]' <<<"$info"; }

if (($# == 0)); then
  list_commands
  exit 0
fi

# Longest prefix of argv that names a command.
node=$(jq -c '.meta' <<<"$info")
attr=drvs
while (($#)); do
  child=$(jq -c --arg w "$1" '.children[$w] // empty' <<<"$node")
  [[ -n $child ]] || break
  node=$child
  attr+=".$(jq -n --arg w "$1" '$w')"
  shift
done

if [[ $(jq -r '.runnable' <<<"$node") != true ]]; then
  echo "$NARGS_NAME: unknown command: $1" >&2
  list_commands >&2
  exit "$EXIT_USAGE"
fi

out=$(nargs_build "$attr")
exec "$out" "$@"
