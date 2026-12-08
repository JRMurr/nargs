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

check_exit() {
  local want=$1; shift
  local code=0
  "$@" >/dev/null 2>&1 || code=$?
  [[ $code == "$want" ]] || fail "$* exited $code, want $want"
}

dev=$(nix-build --no-out-link "$repo" -A mkCliTest --argstr name dev --argstr file commands.nix)/bin/dev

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
check $'broken\ngreet\ngreet loud\nnixpkgs' "$dev"
check_exit 1 "$dev" broken
check_exit 2 "$dev" nope

mkdir -p sub && cd sub
check "hello world" "$dev" greet
cd "$plain"

# Edits apply without rebuilding dev.
sed -i 's/hello/howdy/' commands.nix
check "howdy world" "$dev" greet

# No git: walk up to the commands file.
nogit="$work/nogit"
cp -r "$repo/examples/plain" "$nogit"
mkdir -p "$nogit/sub"
(cd "$nogit/sub" && check "hello world" "$dev" greet)

# Flake project.
flake=$(project flake)
cd "$flake"
nix flake lock --override-input nixpkgs "path:$nixpkgs" 2>/dev/null
git add -A
locked=$(nix eval --raw --impure --expr "(builtins.getFlake \"$flake\").inputs.nixpkgs.outPath")
check $'running nixpkgs\n'"$locked" "$dev" nixpkgs
check "$locked" "$dev" pkgs-path
check "overlaid" "$dev" overlay
check $'hi from input\n'"$locked" "$dev" greeting

# The project is not copied to the store: an unreadable tracked file is fine.
echo secret >unreadable && git add unreadable && chmod 000 unreadable
check "overlaid" "$dev" overlay
chmod 644 unreadable

rm -rf "${work:?}"/{plain,nogit,flake}
}

echo "evaluator: nix"
run_suite nix

if command -v iets >/dev/null; then
  echo "evaluator: iets"
  run_suite iets
else
  echo "evaluator: iets (skipped, not on PATH)"
fi

echo "ok"
