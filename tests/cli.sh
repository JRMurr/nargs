#!/usr/bin/env bash
# Integration tests for the `dev` CLI. Needs a nix daemon; runs outside the sandbox.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
nixpkgs=$(nix-instantiate --eval -E '(import <nixpkgs> {}).path' | tr -d '"')
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }

check() {
  local want=$1; shift
  local got
  got=$("$@" 2>"$work/stderr") || fail "$* exited $?: $(cat "$work/stderr")"
  [[ "$got" == "$want" ]] || fail "$*"$'\n'"want: $want"$'\n'"got:  $got"$'\n'"stderr: $(cat "$work/stderr")"
}

# Fails unless the command exits non-zero with stderr matching a regex.
check_err() {
  local want=$1; shift
  if "$@" >/dev/null 2>"$work/stderr"; then fail "$* succeeded, want failure"; fi
  grep -qE "$want" "$work/stderr" || fail "$* stderr lacks /$want/: $(cat "$work/stderr")"
}

check_exit() {
  local want=$1; shift
  local code=0
  "$@" >/dev/null 2>&1 || code=$?
  [[ $code == "$want" ]] || fail "$* exited $code, want $want"
}

# Fails unless the command succeeds with stdout containing each given line.
check_has() {
  local -a want=()
  while [[ $1 != -- ]]; do want+=("$1"); shift; done
  shift
  local got line
  got=$("$@" 2>"$work/stderr") || fail "$* exited $?: $(cat "$work/stderr")"
  for line in "${want[@]}"; do
    grep -qF -- "$line" <<<"$got" || fail "$* lacks: $line"$'\n'"got: $got"
  done
}

# Built through the flake, which bakes in iets.
dev=$(nix build --no-link --print-out-paths --impure --expr "
  (builtins.getFlake \"$repo\").lib.mkCli (import <nixpkgs> { }) { name = \"dev\"; file = \"commands.nix\"; }
")/bin/dev
grep -q '^export NARGS_DEFAULT_EVALUATOR=iets$' "$dev" || fail "default evaluator is not iets"
share=$(dirname "$dev")/../share
fish=$(nix-build --no-out-link '<nixpkgs>' -A fish)/bin/fish
zsh=$(nix-build --no-out-link '<nixpkgs>' -A zsh)/bin/zsh
# Real nix, not a wrapper on PATH, to test with experimental features off.
realnix=$(nix-build --no-out-link '<nixpkgs>' -A nix)/bin

# Completion candidates via each shell's script, for the words typed so far.
# The scripts find `dev` on PATH.
devbin=$(dirname "$dev")
complete_bash() {
  PATH=$devbin:$PATH bash -c 'source "$1"; COMP_WORDS=("${@:2}"); COMP_CWORD=$(($# - 2)); _nargs_dev; printf "%s\n" "${COMPREPLY[@]}"' \
    _ "$share/bash-completion/completions/dev" dev "$@"
}
complete_fish() {
  PATH=$devbin:$PATH "$fish" --no-config -c 'source $argv[1]; complete -C "dev $argv[2]"' "$share/fish/vendor_completions.d/dev.fish" "$*"
}
# _describe is stubbed to print what it was given.
complete_zsh() {
  PATH=$devbin:$PATH "$zsh" -fc 'compdef() { :; }; _describe() { print -rl -- "${(@P)2}"; }; source "$1"; words=(dev "${@:2}"); CURRENT=$#words; _nargs_dev' \
    _ "$share/zsh/site-functions/_dev" "$@"
}

project() {
  local dir="$work/$1"
  cp -r "$repo/examples/$1" "$dir"
  chmod -R u+w "$dir"
  git -C "$dir" init -q
  git -C "$dir" add -A
  echo "$dir"
}

run_suite() {
export NARGS_EVALUATOR=$1
# Plain (no flake) project.
plain=$(project plain)
cd "$plain"
check "hello world" "$dev" greet
check "hello you" "$dev" greet you
check "HELLO a b" "$dev" greet loud a b
check "$nixpkgs" "$dev" nixpkgs
check $'broken\ndeploy       deploy a service\ngreet        say hello\ngreet loud\nmisc         odds and ends\nmisc echo    print args\nnixpkgs\ntools        greeting tools\ntools hello' "$dev"
check "yo" "$dev" tools hello
check "a b" "$dev" misc echo a b
check "tools hello" "$dev" tools
check_exit 2 "$dev" tools nope
check_exit 125 "$dev" broken
check_exit 2 "$dev" nope

# Flags: parsed anywhere, defaulted, rejected when unknown.
check "deploying web api to staging" "$dev" deploy web api
check "would deploy web to prod" "$dev" deploy web -ne prod
check "deploying --help to prod" "$dev" deploy --env=prod -- --help
check_exit 2 "$dev" deploy --nope
# Its wrapper sees the flags.
check "target: prod" bash -c '"$1" deploy web -e prod 2>&1 >/dev/null' _ "$dev"

# Help: anywhere before `--`, never builds (broken still helps).
check_has "deploy a service" "Usage: dev deploy [OPTIONS] [ARGS]..." "target environment [default: staging]" "-n, --dry-run" -- "$dev" deploy web --help
check_has "Usage: dev greet [ARGS]..." "Commands:" "greet loud" -- "$dev" greet -h
check_has "Usage: dev broken" -- "$dev" broken --help
check $'odds and ends\n\nmisc echo  print args' "$dev" misc --help

# Color on a terminal only, unless NO_COLOR.
script=$(nix-build --no-out-link '<nixpkgs>' -A util-linux)/bin/script
check $'\e[2mmisc\e[0m \e[1;36mecho\e[0m  print args\r' env SHELL="$(command -v bash)" "$script" -qc "$dev misc" /dev/null
check $'misc echo  print args\r' env SHELL="$(command -v bash)" NO_COLOR=1 "$script" -qc "$dev misc" /dev/null
check "$("$dev")" "$dev" --help
# No flags: argv untouched, `--` included.
check "-- --help" "$dev" misc echo -- --help
check_has "print args" -- "$dev" misc echo a -h
check_err "unexpected argument '--nope'" "$dev" deploy --nope
# Usage names the command as typed.
check_err "Usage: dev deploy " "$dev" deploy --nope
# A flag's value is never help, even when other args are bad.
check_exit 2 "$dev" deploy -e -h --nope

# Completion: children of the node the typed words reach, with descriptions.
check $'broken\t\ndeploy\tdeploy a service\ngreet\tsay hello\nmisc\todds and ends\nnixpkgs\t\ntools\tgreeting tools' "$dev" __complete
check $'loud\t' "$dev" __complete greet
check $'echo\tprint args' "$dev" __complete misc
check "" "$dev" __complete nope
check "" "$dev" __complete greet loud
check "greet" complete_bash gr
check $'echo' complete_bash misc ""
check $'greet\tsay hello' complete_fish gr
check $'echo\tprint args' complete_fish misc ""
check $'echo:print args' complete_zsh misc ""
check $'broken\ndeploy:deploy a service\ngreet:say hello\nmisc:odds and ends\nnixpkgs\ntools:greeting tools' complete_zsh ""
# Leaf args fall back to files.
check "commands.nix" complete_fish misc echo commands.
"$dev" __completions bash | cmp -s - "$share/bash-completion/completions/dev" || fail "__completions bash differs from shipped file"

mkdir -p sub && cd sub
check "hello world" "$dev" greet
cd "$plain"

check "hello world" env NARGS_ROOT=. "$dev" greet

if [[ $NARGS_EVALUATOR == nix ]]; then
  check "hello world" env PATH="$realnix:$PATH" NIX_CONFIG="experimental-features =" "$dev" greet
fi

# Edits apply without rebuilding dev.
sed -i 's/echo "hello/echo "howdy/' commands.nix
check "howdy world" "$dev" greet

# No git: walk up to the commands file.
nogit="$work/nogit"
cp -r "$repo/examples/plain" "$nogit"
mkdir -p "$nogit/sub"
(cd "$nogit/sub" && check "hello world" "$dev" greet)

# Project in a subdir of a repo without a root commands file.
mono="$work/mono"
mkdir -p "$mono"
git -C "$mono" init -q
cp -r "$repo/examples/plain" "$mono/svc"
(cd "$mono/svc" && check "hello world" "$dev" greet)

# Flake project.
flake=$(project flake)
cd "$flake"
check_err "nix flake lock" "$dev" overlay
nix flake lock --override-input nixpkgs "path:$nixpkgs" 2>/dev/null
git add -A
locked=$(nix eval --raw --impure --expr "(builtins.getFlake \"$flake\").inputs.nixpkgs.outPath")
check $'running nixpkgs\n'"$locked" "$dev" nixpkgs
check "$locked" "$dev" pkgs-path
check "overlaid" "$dev" overlay
check "overlaid" "$dev" overlay ns greeting
check $'hi from input\n'"$locked" "$dev" greeting

# The project is not copied to the store: an unreadable tracked file is fine.
echo secret >unreadable && git add unreadable && chmod 000 unreadable
check "overlaid" "$dev" overlay
chmod 644 unreadable

# A non-flake nixpkgs input; a relative input of a sub-flake locked with `dir`.
inputs="$work/inputs"
mkdir -p "$inputs" "$work/outer/sub/x"
echo '{ outputs = _: { msg = "from x"; }; }' >"$work/outer/sub/x/flake.nix"
echo '{ inputs.x.url = "path:./x"; outputs = { x, ... }: { inherit (x) msg; }; }' >"$work/outer/sub/flake.nix"
cat >"$inputs/flake.nix" <<EOF
{
  inputs.nixpkgs = { url = "path:$nixpkgs"; flake = false; };
  inputs.sub.url = "path:$work/outer?dir=sub";
  outputs = _: { };
}
EOF
cat >"$inputs/commands.nix" <<'EOF'
{ pkgs, inputs, command, ... }: {
  pkgs-path = command "pkgs-path" { } "echo ${toString pkgs.path}";
  msg = command "msg" { } "echo ${inputs.sub.msg}";
}
EOF
cd "$inputs"
git init -q && git add -A
nix flake lock 2>/dev/null
git add -A
locked=$(nix eval --raw --impure --expr "(builtins.getFlake \"$inputs\").inputs.nixpkgs.outPath")
check "$locked" "$dev" pkgs-path
check "from x" "$dev" msg

# One bad command or helper attr does not break the rest.
bad="$work/bad"
mkdir -p "$bad"
cat >"$bad/commands.nix" <<'EOF'
{ command, namespace, ... }: {
  ok = command "ok" { } "echo ok";
  ns = namespace { _description = 1; x = command "x" { } "echo x"; };
  typo = command "typo" { descrption = "x"; } "echo typo";
  num = command "num" { description = 1; } "echo num";
  fails = command "fails" { } "exit 3";
  helper = throw "helper evaluated";
}
EOF
cd "$bad"
check "ok" "$dev" ok
check_err "typo.*unknown option" "$dev" typo
check_exit 125 "$dev" typo
check_err "num.*description" "$dev" num
# The command's own exit code passes through.
check_exit 3 "$dev" fails
# Listing still succeeds; the bad command is reported on stderr.
check $'fails\nns x\nnum\nok\ntypo' "$dev"
grep -q "typo.*unknown option" "$work/stderr" || fail "listing stderr lacks typo error: $(cat "$work/stderr")"
grep -q "num.*description" "$work/stderr" || fail "listing stderr lacks num error: $(cat "$work/stderr")"
grep -q "ns.*_description" "$work/stderr" || fail "listing stderr lacks ns error: $(cat "$work/stderr")"
check "x" "$dev" ns x
check $'fails\t\nns\t\nnum\t\nok\t\ntypo\t' "$dev" __complete

# Settings baked into the CLI do not leak into commands; the user's override does.
leak="$work/leak"
mkdir -p "$leak"
cat >"$leak/commands.nix" <<'EOF'
{ command, ... }: {
  env = command "env" { } "env | grep '^NARGS_' | cut -d= -f1 | sort";
}
EOF
cd "$leak"
check "NARGS_EVALUATOR" "$dev" env

rm -rf "${work:?}"/{plain,nogit,mono,flake,inputs,outer,bad,leak}
}

echo "evaluator: nix"
run_suite nix

# PATH with each dir holding an `iets` replaced by a copy of symlinks without it,
# keeping the dir's other tools (e.g. a system bin with nix and git).
path_without_iets() {
  local dir file shadow i=0
  local -a dirs kept=()
  IFS=: read -ra dirs <<<"$PATH"
  for dir in "${dirs[@]}"; do
    if [[ ! -e $dir/iets ]]; then
      kept+=("$dir")
      continue
    fi

    shadow="$work/path-$((i++))"
    mkdir -p "$shadow"
    for file in "$dir"/*; do
      [[ ${file##*/} == iets ]] || ln -s "$file" "$shadow/"
    done
    kept+=("$shadow")
  done
  (IFS=:; echo "${kept[*]}")
}

# iets comes from the flake, not PATH.
PATH=$(path_without_iets)
hash -r
! command -v iets >/dev/null || fail "iets still on PATH; test would not prove it is baked in"
echo "evaluator: iets"
run_suite iets

echo "ok"
