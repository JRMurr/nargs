# Body of the generated CLI; mkcli.nix prepends the NARGS_* settings.

evaluator=${NARGS_EVALUATOR:-$NARGS_DEFAULT_EVALUATOR}

EXIT_USAGE=2
# nargs failed (setup, eval, build) before running the command, as with env(1).
# A command that itself exits 125 is indistinguishable.
EXIT_NARGS=125

die() { echo "$NARGS_NAME: $*" >&2; exit "$EXIT_NARGS"; }

# Completion script for a shell. It runs `$NARGS_NAME __complete` from PATH at
# each TAB, so one installed copy serves every project and follows edits.
completions() {
  local fn
  fn=_nargs_${NARGS_NAME//[^a-zA-Z0-9_]/_}

  case $1 in
    bash) sed -e "s|@fn@|$fn|g" -e "s|@name@|$NARGS_NAME|g" <<'EOS'
@fn@() {
  local IFS=$'\n'
  COMPREPLY=($(compgen -W "$('@name@' __complete "${COMP_WORDS[@]:1:COMP_CWORD-1}" 2>/dev/null | cut -f1)" -- "${COMP_WORDS[COMP_CWORD]}"))
}
complete -o default -F @fn@ '@name@'
EOS
    ;;
    zsh) sed -e "s|@fn@|$fn|g" -e "s|@name@|$NARGS_NAME|g" <<'EOS'
#compdef @name@
@fn@() {
  local -a items
  local line name desc
  for line in "${(@f)$('@name@' __complete "${(@)words[2,CURRENT-1]}" 2>/dev/null)}"; do
    [[ -n $line ]] || continue
    name=${line%%$'\t'*}
    desc=${line#*$'\t'}
    items+=("${name//:/\\:}${desc:+:$desc}")
  done
  if (( ${#items} )); then _describe command items; else _files; fi
}
compdef @fn@ '@name@'
EOS
    ;;
    fish) sed -e "s|@fn@|$fn|g" -e "s|@name@|$NARGS_NAME|g" <<'EOS'
function @fn@
  set -l items ('@name@' __complete (commandline -opc)[2..] 2>/dev/null)
  if set -q items[1]
    printf '%s\n' $items
  else
    __fish_complete_path (commandline -ct)
  end
end
complete -c '@name@' -f -a "(@fn@)"
EOS
    ;;
    *) die "completions: unknown shell '$1' (bash, zsh, fish)" ;;
  esac
}

if [[ ${1-} == __completions ]]; then
  completions "${2-}"
  exit 0
fi

find_root() {
  if [[ -n ${NARGS_ROOT:-} ]]; then
    realpath "$NARGS_ROOT"
    return
  fi

  local toplevel
  if toplevel=$(git rev-parse --show-toplevel 2>/dev/null) && [[ -e $toplevel/$NARGS_FILE ]]; then
    echo "$toplevel"
    return
  fi

  local dir=$PWD
  while true; do
    if [[ -e ${dir%/}/$NARGS_FILE ]]; then
      echo "$dir"
      return
    fi
    [[ $dir != / ]] || break
    dir=$(dirname "$dir")
  done

  die "no $NARGS_FILE found"
}

# Evaluates an attr of entry.nix to JSON.
nargs_eval() {
  case $evaluator in
    nix) nix-instantiate --eval --strict --json "${entry[@]}" -A "$1" ;;
    iets) iets eval --impure --json "${entry[@]}" -A "$1" ;;
    *) die "unknown evaluator: $evaluator" ;;
  esac
}

# Builds the command at a JSON list of keys and prints the out path.
# Keys go in as data, not an -A path, so none needs quoting or can be a functor.
nargs_build() {
  case $evaluator in
    nix) nix-build --quiet --no-out-link "${entry[@]}" --argstr path "$1" -A drv ;;
    # Without -o, iets links nothing: the same as --no-out-link.
    iets) iets build --impure "${entry[@]}" --argstr path "$1" -A drv ;;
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

# Prints the runnable commands under a meta node as paths from the root
# (the node is at $path), with descriptions aligned after the widest path.
# Commands with an opts error are listed, their errors printed to stderr.
list_commands() {
  jq -r '.. | objects | select(.error? | type == "string") | .error' <<<"$node" >&2

  jq -r --argjson path "$path" '
    def cmds(p): .children[] | (p + [.name]) as $q
      | (if .runnable then { path: ($q | join(" ")), description: .description } else empty end),
        cmds($q);
    [cmds($path)] | sort_by(.path)
    | (map(.path | length) | max // 0) as $width
    | .[]
    | if .description == "" then .path
      else .path + (" " * ($width - (.path | length) + 2)) + .description end
  ' <<<"$node"
}

node=$(nargs_eval meta) || exit "$EXIT_NARGS"

# Children of the node the given words reach, as `name<TAB>description`.
# Prints nothing if a word names no child.
if [[ ${1-} == __complete ]]; then
  shift
  jq -r '
    reduce $ARGS.positional[] as $w (.; if . == null then null else first(.children[] | select(.name == $w)) // null end)
    | select(. != null) | .children[] | "\(.name)\t\(.description)"
  ' --args -- "$@" <<<"$node"
  exit 0
fi

# Longest prefix of argv that names a command or namespace, as a JSON list.
path='[]'
while (($#)); do
  child=$(jq -c --arg w "$1" 'first(.children[] | select(.name == $w)) // empty' <<<"$node")
  [[ -n $child ]] || break
  node=$child
  path=$(jq -c --arg w "$1" '. + [$w]' <<<"$path")
  shift
done

if [[ $(jq -r '.runnable' <<<"$node") != true ]]; then
  if (($# == 0)); then
    list_commands
    exit 0
  fi

  # jq prints it whole: $(...) would strip a word's trailing newlines.
  jq -r --arg name "$NARGS_NAME" --arg w "$1" '"\($name): unknown command: \(. + [$w] | join(" "))"' <<<"$path" >&2
  list_commands >&2
  exit "$EXIT_USAGE"
fi

error=$(jq -r '.error // empty' <<<"$node")
[[ -z $error ]] || die "$error"

out=$(nargs_build "$path") || exit "$EXIT_NARGS"
exec "$out" "$@"
